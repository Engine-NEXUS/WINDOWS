//! Hand Mode alignment bench (SYNTHETIC traces). Drives the real `hand::engine` / `hand::filter`
//! with generated MediaPipe-shaped landmarks and compares mapping / filtering / click methods.
//! Nothing here proves real-camera accuracy: noise, latency and pinch-coupled drift are assumptions.
use handbench::engine::{Action, Config, Engine};
use handbench::filter::{OneEuro, OneEuroParams};
use handbench::pose::{self, Hand, Pt};
use std::f64::consts::PI;

// ── randomness ───────────────────────────────────────────────────────────────────────────
struct Rng(u64);
impl Rng {
    fn u(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn g(&mut self) -> f64 {
        let (a, b) = (self.u().max(1e-12), self.u());
        (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos()
    }
}

// ── synthetic hand ───────────────────────────────────────────────────────────────────────
#[derive(Clone, Copy, Default)]
struct HS {
    cx: f64,
    cy: f64,
    /// 0 open .. 1 thumb on index tip
    pinch: f64,
    tilt_pinky: bool,
    fist: bool,
}

/// Same geometry as NEXUS's own test fixture (pose.rs), translated so the palm centre is (cx, cy).
fn make_hand(s: &HS) -> Hand {
    let mut h = [Pt::default(); 21];
    let base_x = [0.46, 0.50, 0.54, 0.58];
    h[0] = Pt { x: 0.52, y: 0.80, z: 0.0 };
    for (k, &bx) in base_x.iter().enumerate() {
        let m = 5 + 4 * k;
        let y = 0.60;
        h[m] = Pt { x: bx, y, z: 0.0 };
        let ext = !s.fist && !(k == 3 && s.tilt_pinky && false);
        if ext {
            h[m + 1] = Pt { x: bx, y: y - 0.07, z: 0.0 };
            h[m + 2] = Pt { x: bx, y: y - 0.12, z: 0.0 };
            h[m + 3] = Pt { x: bx, y: y - 0.17, z: 0.0 };
        } else {
            h[m + 1] = Pt { x: bx, y: y - 0.05, z: 0.0 };
            h[m + 2] = Pt { x: bx, y: y - 0.01, z: 0.0 };
            h[m + 3] = Pt { x: bx, y: y + 0.04, z: 0.0 };
        }
    }
    if s.tilt_pinky && !s.fist {
        // field test 2: a tilted palm read pinky ratio ~1.08 (straight > 1.12)
        h[20] = Pt { x: 0.58, y: 0.507, z: 0.0 };
    }
    h[1] = Pt { x: 0.47, y: 0.74, z: 0.0 };
    h[2] = Pt { x: 0.42, y: 0.69, z: 0.0 };
    h[3] = Pt { x: 0.38, y: 0.63, z: 0.0 };
    let open = (0.35, 0.57);
    let shut = (h[8].x - 0.012, h[8].y + 0.01);
    let p = s.pinch.clamp(0.0, 1.0);
    h[4] = Pt { x: open.0 + (shut.0 - open.0) * p, y: open.1 + (shut.1 - open.1) * p, z: 0.0 };
    if s.fist {
        h[4] = Pt { x: h[8].x, y: h[8].y, z: 0.0 };
    }
    let (dx, dy) = (s.cx - 0.52, s.cy - 0.64);
    for q in h.iter_mut() {
        q.x += dx;
        q.y += dy;
    }
    h
}

#[derive(Clone, Copy)]
struct Noise {
    /// whole-hand (common-mode) jitter per frame, frame units, AR(1)
    common: f64,
    rho: f64,
    /// independent per-landmark jitter
    each: f64,
}

// ── camera / pipeline timing ──────────────────────────────────────────────────────────────
#[derive(Clone, Copy, PartialEq)]
enum Clock {
    Arrival,
    Capture,
}

#[derive(Clone, Copy)]
struct Cam {
    fps: f64,
    /// capture -> Rust arrival = base + U(0, jitter)
    lat_base: f64,
    lat_jitter: f64,
}

// ── pointer methods ───────────────────────────────────────────────────────────────────────
#[derive(Clone, Copy)]
enum Kind {
    /// The real NEXUS engine with these overrides.
    Rel { base: f64, accel: f64, min_cutoff: f64, beta: f64, lead: bool, rewind: u64 },
    /// `Config::new` untouched: what the app uses.
    Product,
    /// Absolute: calibrated box of `region` frame-widths maps to the whole monitor.
    Abs { region: f64, min_cutoff: f64, beta: f64 },
}

#[derive(Clone, Copy)]
struct Method {
    name: &'static str,
    kind: Kind,
    clock: Clock,
    /// Offline click policy: None = the engine's own click (Rel only), Some(thr) = freeze at the
    /// last frame before the pinch ratio first fell below `thr` in this press ("pinch onset").
    onset: Option<f64>,
}

const CUR: Kind = Kind::Rel { base: 2.4, accel: 2.2, min_cutoff: 1.5, beta: 18.0, lead: true, rewind: 150 };

struct Abs {
    fx: OneEuro,
    fy: OneEuro,
    region: f64,
    w: f64,
    h: f64,
}
impl Abs {
    fn map(&mut self, p: (f64, f64), t: f64) -> (f64, f64) {
        let (x, y) = (self.fx.filter(p.0, t), self.fy.filter(p.1, t));
        // centre of the box = frame centre (0.5, 0.55); mirrored like the engine
        let u = 0.5 - (x - 0.5) / self.region;
        // isotropic: a vertical frame unit is 0.75 of a horizontal one (4:3 camera)
        let v = 0.5 + (y - 0.55) * 0.75 * self.w / self.region / self.h;
        ((u * self.w).clamp(0.0, self.w - 1.0), (v * self.h).clamp(0.0, self.h - 1.0))
    }
}

enum Pipe {
    Rel(Engine, bool),
    Abs(Abs),
}

struct FrameOut {
    t_cap: f64,
    t_arr: f64,
    cur: (f64, f64),
    ratio: f64,
}

struct Run {
    frames: Vec<FrameOut>,
    engine_clicks: Vec<(f64, f64, f64)>,
    gestures: usize,
    locked_frames: usize,
    disarmed: bool,
}

struct Sim {
    pipe: Pipe,
    m: Method,
    cam: Cam,
    noise: Noise,
    rng: Rng,
    ar: (f64, f64),
    lat_ema: f64,
    next_cap: f64,
    out: Run,
    last_cur: (f64, f64),
    gestures_on: bool,
}

impl Sim {
    fn new(m: Method, cam: Cam, noise: Noise, seed: u64, screen: (f64, f64), start: (f64, f64), gestures: bool) -> Self {
        let pipe = match m.kind {
            Kind::Rel { base, accel, min_cutoff, beta, rewind, lead } => {
                let mut c = Config::new(screen);
                c.base_gain = base;
                c.accel_gain = accel;
                c.max_lead = if lead { 0.04 } else { 0.0 };
                c.filter = OneEuroParams { min_cutoff, beta, d_cutoff: 1.0 };
                c.rewind_ms = rewind;
                c.gestures = gestures;
                let mut e = Engine::new(c);
                let _ = e.set_armed(true, "bench");
                e.seed_cursor(start.0 as i32, start.1 as i32);
                Pipe::Rel(e, lead)
            }
            Kind::Product => {
                let mut c = Config::new(screen);
                c.gestures = gestures;
                let mut e = Engine::new(c);
                let _ = e.set_armed(true, "bench");
                e.seed_cursor(start.0 as i32, start.1 as i32);
                Pipe::Rel(e, false)
            }
            Kind::Abs { region, min_cutoff, beta } => {
                let p = OneEuroParams { min_cutoff, beta, d_cutoff: 1.0 };
                Pipe::Abs(Abs { fx: OneEuro::new(p), fy: OneEuro::new(p), region, w: screen.0, h: screen.1 })
            }
        };
        Sim {
            pipe,
            m,
            cam,
            noise,
            rng: Rng(seed | 1),
            ar: (0.0, 0.0),
            lat_ema: 0.0,
            next_cap: 0.0,
            out: Run { frames: vec![], engine_clicks: vec![], gestures: 0, locked_frames: 0, disarmed: false },
            last_cur: start,
            gestures_on: gestures,
        }
    }

    /// Advance true time to `now` (ms); `hand_at(t)` gives the true hand at capture time t.
    /// Frames are processed at their arrival time, in order (single in-flight pipeline).
    fn advance(&mut self, now: f64, hand_at: &dyn Fn(f64) -> HS) {
        while self.next_cap <= now {
            let t_cap = self.next_cap;
            self.next_cap += 1000.0 / self.cam.fps;
            let lat = self.cam.lat_base + self.rng.u() * self.cam.lat_jitter;
            let t_arr = t_cap + lat;
            let s = hand_at(t_cap);
            let mut h = make_hand(&s);
            let n = self.noise;
            let k = (1.0 - n.rho * n.rho).sqrt();
            self.ar = (n.rho * self.ar.0 + k * n.common * self.rng.g(), n.rho * self.ar.1 + k * n.common * self.rng.g());
            for q in h.iter_mut() {
                q.x += self.ar.0 + n.each * self.rng.g();
                q.y += self.ar.1 + n.each * self.rng.g();
            }
            let ratio = pose::pinch_ratio(&h, 8);
            let t_eng = if self.m.clock == Clock::Arrival { t_arr } else { t_cap };
            self.lat_ema = if self.lat_ema == 0.0 { lat } else { 0.8 * self.lat_ema + 0.2 * lat };
            let cur = match &mut self.pipe {
                Pipe::Rel(e, lead) => {
                    e.set_predict_ms(if *lead { self.lat_ema * 0.7 } else { 0.0 });
                    let (acts, snap) = e.step(t_eng.round() as u64, Some(&h));
                    for a in acts {
                        match a {
                            Action::Click { x, y, .. } => self.out.engine_clicks.push((t_arr, x as f64, y as f64)),
                            Action::Gesture(_) => self.out.gestures += 1,
                            Action::ArmChanged { armed: false, .. } => self.out.disarmed = true,
                            _ => {}
                        }
                    }
                    if snap.gesture != "" {
                        self.out.locked_frames += 1;
                    }
                    (snap.cursor.0 as f64, snap.cursor.1 as f64)
                }
                Pipe::Abs(a) => {
                    let c = a.map(pose::palm_center(&h), t_eng / 1000.0);
                    (c.0.round(), c.1.round())
                }
            };
            self.last_cur = cur;
            self.out.frames.push(FrameOut { t_cap, t_arr, cur, ratio });
        }
    }

    /// The cursor the user SEES at true time t: the newest output that has arrived.
    fn shown(&self, t: f64) -> (f64, f64) {
        self.out.frames.iter().rev().find(|f| f.t_arr <= t).map(|f| f.cur).unwrap_or(self.last_cur)
    }

    /// Clicks by the method's policy (engine click or offline onset freeze).
    fn clicks(&self) -> Vec<(f64, f64, f64)> {
        let Some(thr) = self.m.onset else { return self.out.engine_clicks.clone() };
        let f = &self.out.frames;
        let mut v = vec![];
        let mut i = 0;
        while i < f.len() {
            if f[i].ratio < 0.38 {
                // press: walk back to the frame before the ratio first fell below `thr`
                let mut j = i;
                while j > 0 && f[j - 1].ratio < thr {
                    j -= 1;
                }
                let lock = if j > 0 { f[j - 1].cur } else { f[j].cur };
                v.push((f[i].t_arr, lock.0, lock.1));
                while i < f.len() && f[i].ratio < 0.6 {
                    i += 1;
                }
            }
            i += 1;
        }
        v
    }
}

fn min_jerk(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (10.0 - 15.0 * t + 6.0 * t * t)
}

// ── metrics ───────────────────────────────────────────────────────────────────────────────
fn mean_sd(v: &[(f64, f64)]) -> ((f64, f64), f64, f64) {
    let n = v.len() as f64;
    let mx = v.iter().map(|p| p.0).sum::<f64>() / n;
    let my = v.iter().map(|p| p.1).sum::<f64>() / n;
    let sd = (v.iter().map(|p| (p.0 - mx).powi(2) + (p.1 - my).powi(2)).sum::<f64>() / n).sqrt();
    let maxd = v.iter().map(|p| ((p.0 - mx).powi(2) + (p.1 - my).powi(2)).sqrt()).fold(0.0, f64::max);
    ((mx, my), sd, maxd)
}

fn pct(mut v: Vec<f64>, p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((p / 100.0) * (v.len() - 1) as f64).round() as usize]
}

const SCREEN: (f64, f64) = (1920.0, 1080.0);
const START: (f64, f64) = (960.0, 540.0);

fn methods() -> Vec<Method> {
    let rel = |base, accel, lead, rewind| Kind::Rel { base, accel, min_cutoff: 1.5, beta: 18.0, lead, rewind };
    vec![
        Method { name: "A before (rel, lead, arrival clock, rewind150)", kind: CUR, clock: Clock::Arrival, onset: None },
        Method { name: "P product defaults (the engine as shipped, capture clock)", kind: Kind::Product, clock: Clock::Capture, onset: None },
        Method { name: "B current, capture clock", kind: CUR, clock: Clock::Capture, onset: None },
        Method { name: "C current, no lead", kind: rel(2.4, 2.2, false, 150), clock: Clock::Arrival, onset: None },
        Method { name: "D capture clock + no lead", kind: rel(2.4, 2.2, false, 150), clock: Clock::Capture, onset: None },
        Method { name: "E D + precision gain (1.0..7.7)", kind: rel(1.0, 6.7, false, 150), clock: Clock::Capture, onset: None },
        Method { name: "F E + onset-freeze click", kind: rel(1.0, 6.7, false, 150), clock: Clock::Capture, onset: Some(0.9) },
        Method { name: "G current + onset-freeze click", kind: CUR, clock: Clock::Arrival, onset: Some(0.9) },
        Method { name: "H absolute box 0.5 + onset click", kind: Kind::Abs { region: 0.5, min_cutoff: 1.5, beta: 18.0 }, clock: Clock::Capture, onset: Some(0.9) },
        Method { name: "I absolute box 0.35 + onset click", kind: Kind::Abs { region: 0.35, min_cutoff: 1.5, beta: 18.0 }, clock: Clock::Capture, onset: Some(0.9) },
        Method { name: "K E with rewind 0", kind: rel(1.0, 6.7, false, 0), clock: Clock::Capture, onset: None },
        Method { name: "L current with rewind 0", kind: rel(2.4, 2.2, true, 0), clock: Clock::Arrival, onset: None },
        Method { name: "J E + stronger filter (0.8/10)", kind: Kind::Rel { base: 1.0, accel: 6.7, min_cutoff: 0.8, beta: 10.0, lead: false, rewind: 150 }, clock: Clock::Capture, onset: Some(0.9) },
    ]
}

const NOISE: Noise = Noise { common: 0.0012, rho: 0.6, each: 0.0015 };

fn cam(fps: f64) -> Cam {
    Cam { fps, lat_base: 35.0, lat_jitter: 40.0 }
}

// S1: still hand jitter.
fn still(m: Method, fps: f64, noise: Noise, screen: (f64, f64), seed: u64) -> (f64, f64, f64) {
    let mut s = Sim::new(m, cam(fps), noise, seed, screen, (screen.0 / 2.0, screen.1 / 2.0), true);
    let f = |_t: f64| HS { cx: 0.5, cy: 0.55, ..Default::default() };
    s.advance(4000.0, &f);
    let pts: Vec<(f64, f64)> = s.out.frames.iter().filter(|f| f.t_cap > 1000.0).map(|f| f.cur).collect();
    let (_, sd, maxd) = mean_sd(&pts);
    let changes = pts.windows(2).filter(|w| w[0] != w[1]).count() as f64 / 3.0;
    (sd, maxd, changes)
}

// S1c: does a still hand make the relative cursor wander (speed-dependent gain does not telescope)?
fn wander(m: Method, seed: u64) -> f64 {
    let mut s = Sim::new(m, cam(30.0), NOISE, seed, SCREEN, START, true);
    let f = |_t: f64| HS { cx: 0.5, cy: 0.55, ..Default::default() };
    s.advance(21000.0, &f);
    let a = mean_sd(&s.out.frames.iter().filter(|f| (1000.0..2000.0).contains(&f.t_cap)).map(|f| f.cur).collect::<Vec<_>>()).0;
    let b = mean_sd(&s.out.frames.iter().filter(|f| f.t_cap > 20000.0).map(|f| f.cur).collect::<Vec<_>>()).0;
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

// S2: reach then stop.
struct Reach {
    overshoot: f64,
    settle_ms: f64,
    lag95_ms: f64,
    travel: f64,
}
fn reach(m: Method, fps: f64, amp: f64, dur: f64, seed: u64) -> Reach {
    let mut s = Sim::new(m, cam(fps), NOISE, seed, SCREEN, START, true);
    let t0 = 300.0;
    let f = move |t: f64| HS { cx: 0.5 + amp * min_jerk((t - t0) / dur), cy: 0.55, ..Default::default() };
    s.advance(t0 + dur + 2000.0, &f);
    let t_stop = t0 + dur;
    let fr = &s.out.frames;
    let fin = mean_sd(&fr.iter().filter(|f| f.t_cap > t_stop + 1400.0).map(|f| f.cur).collect::<Vec<_>>()).0;
    let x0 = fr.iter().find(|f| f.t_cap >= t0).map(|f| f.cur.0).unwrap();
    let dir = (fin.0 - x0).signum();
    let travel = (fin.0 - x0).abs();
    let after: Vec<&FrameOut> = fr.iter().filter(|f| f.t_arr >= t_stop).collect();
    let overshoot = after.iter().map(|f| (f.cur.0 - fin.0) * dir).fold(0.0, f64::max);
    // lag: when the cursor reached half its travel vs when the hand did (t0 + dur/2), in true time
    let lag95 = fr.iter().find(|f| (f.cur.0 - x0) * dir >= 0.5 * travel).map(|f| f.t_arr - (t0 + dur / 2.0)).unwrap_or(f64::NAN);
    let mut settle = 0.0;
    for f in after.iter() {
        if ((f.cur.0 - fin.0).powi(2) + (f.cur.1 - fin.1).powi(2)).sqrt() > 15.0 {
            settle = f.t_arr - t_stop;
        }
    }
    Reach { overshoot, settle_ms: settle, lag95_ms: lag95, travel }
}

// S3: stop, dwell, pinch with pinch-coupled palm drift; error vs the cursor shown at pinch start.
fn click_after_stop(m: Method, fps: f64, dwell: f64, drift: (f64, f64), seed: u64) -> f64 {
    let mut s = Sim::new(m, cam(fps), NOISE, seed, SCREEN, START, false);
    let (t0, dur) = (300.0, 450.0);
    let tp = t0 + dur + dwell; // pinch starts closing
    let (close, hold, open) = (120.0, 100.0, 120.0);
    let f = move |t: f64| {
        let p = if t < tp {
            0.0
        } else if t < tp + close {
            (t - tp) / close
        } else if t < tp + close + hold {
            1.0
        } else {
            (1.0 - (t - tp - close - hold) / open).max(0.0)
        };
        let base = 0.5 + 0.08 * min_jerk((t - t0) / dur);
        HS { cx: base + drift.0 * p, cy: 0.55 + drift.1 * p, pinch: p, ..Default::default() }
    };
    s.advance(tp + 1200.0, &f);
    let aim = s.shown(tp);
    let c = s.clicks();
    match c.first() {
        Some(&(_, x, y)) => ((x - aim.0).powi(2) + (y - aim.1).powi(2)).sqrt(),
        None => f64::INFINITY,
    }
}

// S4: closed-loop target acquisition with a simple simulated user (Fitts / ISO 9241-411 style).
struct Acq {
    hit: bool,
    time_ms: f64,
    err: f64,
}
fn acquire(m: Method, fps: f64, dist: f64, width: f64, seed: u64) -> Acq {
    let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let ang = rng.u() * 2.0 * PI;
    let target = (START.0 + dist * ang.cos(), START.1 + dist * ang.sin() * 0.5);
    let mut s = Sim::new(m, cam(fps), NOISE, seed, SCREEN, START, false);
    // user state
    let mut hand = (0.5, 0.55);
    let mut sub: Option<(f64, f64, (f64, f64), (f64, f64))> = None; // (start, dur, from, to)
    let mut wait_until = 200.0;
    let mut g_est: f64 = match m.kind {
        Kind::Rel { base, .. } => base * SCREEN.0 * 1.4,
        Kind::Abs { region, .. } => SCREEN.0 / region,
        Kind::Product => Config::new(SCREEN).base_gain * SCREEN.0 * 1.4,
    };
    let mut pinch_at: Option<f64> = None;
    let mut inside_seen = 0;
    let mut last_obs: Option<((f64, f64), (f64, f64))> = None;
    let mut t = 0.0;
    let path = std::cell::RefCell::new(Vec::<(f64, (f64, f64), f64)>::new()); // (t, hand, pinch)
    let pinch_of = |pa: Option<f64>, t: f64| -> f64 {
        match pa {
            None => 0.0,
            Some(tp) if t < tp => 0.0,
            Some(tp) if t < tp + 120.0 => (t - tp) / 120.0,
            Some(tp) if t < tp + 220.0 => 1.0,
            Some(tp) => (1.0 - (t - tp - 220.0) / 120.0).max(0.0),
        }
    };
    while t < 6000.0 {
        t += 1.0;
        if let Some((st, d, a, b)) = sub {
            let k = min_jerk((t - st) / d);
            hand = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            if t >= st + d {
                sub = None;
                wait_until = t + 150.0; // reaction / perception
            }
        } else if pinch_at.is_none() && t >= wait_until {
            let c = s.shown(t);
            let e = (target.0 - c.0, target.1 - c.1);
            if let Some((h0, c0)) = last_obs {
                let dh = ((hand.0 - h0.0).powi(2) + (hand.1 - h0.1).powi(2)).sqrt();
                let dc = ((c.0 - c0.0).powi(2) + (c.1 - c0.1).powi(2)).sqrt();
                if dh > 0.004 {
                    g_est = 0.5 * g_est + 0.5 * (dc / dh).clamp(500.0, 20000.0);
                }
            }
            if (e.0.powi(2) + e.1.powi(2)).sqrt() <= width * 0.35 {
                inside_seen += 1;
                if inside_seen >= 2 {
                    pinch_at = Some(t);
                } else {
                    wait_until = t + 80.0;
                }
            } else {
                inside_seen = 0;
                last_obs = Some((hand, c));
                // mirrored x: cursor moves opposite to the image x
                let mut dh = (-e.0 / g_est, e.1 / (g_est * 0.75));
                let mag = (dh.0 * dh.0 + dh.1 * dh.1).sqrt();
                dh.0 = dh.0 * (1.0 + 0.06 * rng.g()) + 0.0015 * rng.g();
                dh.1 = dh.1 * (1.0 + 0.06 * rng.g()) + 0.0015 * rng.g();
                let d = 180.0 + 90.0 * (1.0 + mag / 0.004).log2();
                sub = Some((t, d, hand, (hand.0 + dh.0, hand.1 + dh.1)));
            }
        }
        path.borrow_mut().push((t, hand, pinch_of(pinch_at, t)));
        let pth = path.borrow();
        let look = |tc: f64| -> HS {
            let i = (tc.max(1.0) as usize - 1).min(pth.len() - 1);
            let (_, h, p) = pth[i];
            HS { cx: h.0, cy: h.1, pinch: p, ..Default::default() }
        };
        s.advance(t, &look);
        drop(pth);
        if let Some(tp) = pinch_at {
            if t > tp + 700.0 {
                break;
            }
        }
    }
    let c = s.clicks();
    match (pinch_at, c.first()) {
        (Some(tp), Some(&(tc, x, y))) => {
            let err = ((x - target.0).powi(2) + (y - target.1).powi(2)).sqrt();
            let _ = tp;
            Acq { hit: err <= width / 2.0, time_ms: tc, err }
        }
        _ => Acq { hit: false, time_ms: 6000.0, err: f64::INFINITY },
    }
}

// S5: tilted palm (pinky not straight) pointing with ordinary moves.
fn tilted(m: Method, seed: u64) -> (usize, usize, usize) {
    let mut s = Sim::new(m, cam(30.0), NOISE, seed, SCREEN, START, true);
    // two quick sideways moves of 0.12 frame in 300 ms, a pause between
    let f = |t: f64| {
        let x = if t < 600.0 {
            0.5
        } else if t < 900.0 {
            0.5 + 0.12 * min_jerk((t - 600.0) / 300.0)
        } else if t < 1800.0 {
            0.62
        } else {
            0.62 - 0.12 * min_jerk((t - 1800.0) / 300.0)
        };
        HS { cx: x, cy: 0.55, tilt_pinky: true, ..Default::default() }
    };
    s.advance(3000.0, &f);
    let moved = s.out.frames.windows(2).filter(|w| w[0].cur != w[1].cur).count();
    (s.out.locked_frames, s.out.gestures, moved)
}

// S6: fist pause, then aim and hover still.
fn hover_after_pause(seed: u64) -> (bool, f64) {
    let m = methods()[1];
    let mut s = Sim::new(m, cam(30.0), NOISE, seed, SCREEN, START, true);
    let f = |t: f64| {
        let fist = (300.0..700.0).contains(&t);
        let x = if t < 900.0 { 0.5 } else { 0.5 + 0.06 * min_jerk((t - 900.0) / 400.0) };
        HS { cx: x, cy: 0.55, fist, ..Default::default() }
    };
    s.advance(4000.0, &f);
    // when did it disarm (first frame after which the cursor stops changing is not enough; use flag)
    (s.out.disarmed, 1300.0)
}

fn main() {
    let ms = methods();
    println!("# Hand Mode alignment bench (SYNTHETIC). noise common={} rho={} each={} ; latency 35..75 ms\n", NOISE.common, NOISE.rho, NOISE.each);

    println!("## S1 still-hand jitter, 1920x1080 (px, mean of 20 seeds)");
    println!("| method | fps | sd px | max dev px | cursor changes/s |");
    for m in &ms {
        for fps in [30.0, 15.0] {
            let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
            for sd in 0..20 {
                let r = still(*m, fps, NOISE, SCREEN, 100 + sd);
                a += r.0 / 20.0;
                b += r.1 / 20.0;
                c += r.2 / 20.0;
            }
            println!("| {} | {fps} | {a:.2} | {b:.2} | {c:.1} |", m.name);
        }
    }

    println!("\n## S1b before method jitter vs screen and noise level (30 fps)");
    println!("| screen | noise x | sd px | max dev px |");
    for scr in [(1366.0, 768.0), (1920.0, 1080.0), (3840.0, 2160.0)] {
        for k in [0.5, 1.0, 2.0] {
            let n = Noise { common: NOISE.common * k, rho: NOISE.rho, each: NOISE.each * k };
            let (mut a, mut b) = (0.0, 0.0);
            for sd in 0..20 {
                let r = still(ms[0], 30.0, n, scr, 200 + sd);
                a += r.0 / 20.0;
                b += r.1 / 20.0;
            }
            println!("| {}x{} | {k} | {a:.2} | {b:.2} |", scr.0, scr.1);
        }
    }

    println!("\n## S1c still hand, 20 s: distance the mean cursor wandered (px, median/p90 of 20 seeds)");
    for i in [0usize, 1] {
        let v: Vec<f64> = (0..20).map(|sd| wander(ms[i], 700 + sd)).collect();
        println!("| {} | {:.1} | {:.1} |", ms[i].name, pct(v.clone(), 50.0), pct(v, 90.0));
    }

    println!("\n## S2 reach and stop (30 fps; mean of 20 seeds)");
    println!("| method | move | travel px | overshoot px | settle ms (<=15px) | lag at 50% travel ms |");
    for m in &ms {
        for (amp, dur, lab) in [(0.08, 0.6, "slow 0.08/600ms"), (0.15, 0.3, "fast 0.15/300ms")] {
            let (mut o, mut st, mut lg, mut tr) = (0.0, 0.0, 0.0, 0.0);
            for sd in 0..20 {
                let r = reach(*m, 30.0, amp, dur * 1000.0, 300 + sd);
                o += r.overshoot / 20.0;
                st += r.settle_ms / 20.0;
                lg += r.lag95_ms / 20.0;
                tr += r.travel / 20.0;
            }
            println!("| {} | {lab} | {tr:.0} | {o:.1} | {st:.0} | {lg:.0} |", m.name);
        }
    }

    println!("\n## S3 click error vs the cursor shown when the pinch began (px; median / p90 of 40 seeds)");
    println!("| method | fps | dwell ms | drift | median | p90 |");
    for m in &ms {
        for fps in [30.0, 15.0] {
            for dwell in [0.0, 150.0, 400.0] {
                for (dr, dl) in [((0.0, 0.0), "none"), ((0.0, 0.005), "0.005 down")] {
                    let v: Vec<f64> = (0..40).map(|sd| click_after_stop(*m, fps, dwell, dr, 400 + sd)).collect();
                    println!("| {} | {fps} | {dwell} | {dl} | {:.1} | {:.1} |", m.name, pct(v.clone(), 50.0), pct(v, 90.0));
                }
            }
        }
    }

    println!("\n## S4 closed-loop target acquisition, simulated user (40 trials each)");
    println!("| method | fps | D px | W px | hit % | median time ms | median err px |");
    for m in &ms {
        for fps in [30.0, 15.0] {
            for (d, w) in [(400.0, 48.0), (400.0, 24.0), (900.0, 24.0), (400.0, 12.0)] {
                let r: Vec<Acq> = (0..40).map(|sd| acquire(*m, fps, d, w, 900 + sd)).collect();
                let hit = r.iter().filter(|a| a.hit).count() as f64 / r.len() as f64 * 100.0;
                let tm = pct(r.iter().map(|a| a.time_ms).collect(), 50.0);
                let er = pct(r.iter().map(|a| a.err).collect(), 50.0);
                println!("| {} | {fps} | {d} | {w} | {hit:.0} | {tm:.0} | {er:.1} |", m.name, );
            }
        }
    }

    println!("\n## S5 tilted palm (pinky ratio ~1.08) pointing, gestures ON (product default)");
    let (locked, g, moved) = tilted(ms[1], 7);
    println!("pose={:?}; frames locked as gesture pose: {locked}; gesture commands fired: {g}; frames where cursor moved: {moved}",
        pose::pose(&make_hand(&HS { cx: 0.5, cy: 0.55, tilt_pinky: true, ..Default::default() })));
    println!("blade={:?}", pose::blade_pose(&make_hand(&HS { cx: 0.5, cy: 0.55, tilt_pinky: true, ..Default::default() })));

    println!("\n## S6 fist pause, then aim and hover still ~2.7 s");
    let (dis, _) = hover_after_pause(11);
    println!("disarmed by palm-hold while hovering: {dis}");
}
