//! Offline Hand Mode replay and metrics (dev tool `hand_replay`).
//!
//! `handTrace=true` makes a live session write `hand_trace.jsonl`: one line per camera frame with the 21 landmark numbers
//! (never an image) or `null` when no hand was seen. This module feeds such a trace through the REAL pointer engine
//! (`hand::engine::Engine`) with the trace's own timestamps and measures what the engine did, with no camera, no mouse and
//! no window, so the same recording always gives the same numbers:
//!
//! * actions per segment (clicks, right clicks, drags, scroll notches, gestures, arming changes),
//! * cursor jitter while the hand is meant to be still, and cursor path length,
//! * frame interval and rate (from the trace's timestamps),
//! * click accuracy against intended targets, and false clicks per minute with an upper bound.
//!
//! Trace line formats (all JSON, one per line):
//!   `{"t":1234,"ts":1795873290104.0,"lm":[[x,y,z] x 21]}`   a frame with a hand (`t` = ms since the session began,
//!                                                           `ts` = epoch ms, optional)
//!   `{"t":1267,"lm":null}`                                   a frame with no hand
//!   `{"t":2000,"mark":"still_hand"}`                         starts a named segment (until the next mark)
//! Segments can also come from a separate list (`Segment`), by trace time or by epoch time.

use crate::hand::engine::{Action, Button, Config, Engine};
use crate::hand::pose::{Hand, Pt};
use serde::{Deserialize, Serialize};

/// One parsed line of a trace.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Hand(Vec<[f64; 3]>),
    NoHand,
    Mark(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraceFrame {
    /// Milliseconds since the session began (the engine's clock).
    pub t: u64,
    /// Epoch milliseconds when the page recorded it, if known.
    pub epoch_ms: Option<f64>,
    pub kind: Kind,
}

/// Parse a trace. A malformed LAST line is tolerated (the app may have been killed mid-write); any other bad line is an
/// error naming the line.
pub fn parse_trace(text: &str) -> Result<Vec<TraceFrame>, String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        match parse_line(line) {
            Ok(f) => out.push(f),
            Err(e) if i + 1 == lines.len() => {
                let _ = e; // truncated final line
            }
            Err(e) => return Err(format!("trace line {}: {e}", i + 1)),
        }
    }
    Ok(out)
}

fn parse_line(line: &str) -> Result<TraceFrame, String> {
    let v: serde_json::Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let t = v.get("t").and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64))).ok_or("missing t")?;
    let epoch_ms = v.get("ts").and_then(|x| x.as_f64());
    if let Some(m) = v.get("mark").and_then(|x| x.as_str()) {
        return Ok(TraceFrame { t, epoch_ms, kind: Kind::Mark(m.to_string()) });
    }
    match v.get("lm") {
        Some(serde_json::Value::Null) => Ok(TraceFrame { t, epoch_ms, kind: Kind::NoHand }),
        Some(serde_json::Value::Array(pts)) => {
            if pts.len() != 21 {
                return Err(format!("{} landmarks, expected 21", pts.len()));
            }
            let mut lm = Vec::with_capacity(21);
            for p in pts {
                let a = p.as_array().filter(|a| a.len() == 3).ok_or("landmark is not [x,y,z]")?;
                let n = |k: usize| a[k].as_f64().ok_or("landmark is not a number");
                lm.push([n(0)?, n(1)?, n(2)?]);
            }
            Ok(TraceFrame { t, epoch_ms, kind: Kind::Hand(lm) })
        }
        _ => Err("missing lm".to_string()),
    }
}

/// A named stretch of the recording. Times are trace milliseconds, or epoch milliseconds when `epoch` is set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub name: String,
    pub start_ms: f64,
    pub end_ms: f64,
    #[serde(default)]
    pub epoch: bool,
    /// "still" (no clicks expected, jitter measured), "clicks", "drags", "scroll", "free". Empty = guessed from the name.
    #[serde(default)]
    pub kind: String,
}

/// A click the person meant to make (a target centre), for accuracy scoring.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Truth {
    pub t_ms: f64,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub epoch: bool,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub screen: (f64, f64),
    /// Start already armed (a trace usually begins after arming; the arming gesture itself is replayed either way).
    pub armed: bool,
    pub segments: Vec<Segment>,
    pub truth: Vec<Truth>,
    /// A click within this many pixels of its target counts as a hit.
    pub hit_tol_px: f64,
    /// A click this close in time (ms) to an intended click is matched to it.
    pub match_window_ms: f64,
    /// Tab / window gestures on (they are off in the engine by default).
    pub gestures: bool,
}

impl Options {
    pub fn new(screen: (f64, f64)) -> Self {
        Self { screen, armed: true, segments: Vec::new(), truth: Vec::new(), hit_tol_px: 10.0, match_window_ms: 600.0, gestures: false }
    }
}

/// A rate with a stated uncertainty: `upper95` is the one-sided 95% upper bound ("rule of three" for zero events).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rate {
    pub count: u32,
    pub minutes: f64,
    pub per_min: Option<f64>,
    pub upper95_per_min: Option<f64>,
}

pub fn rate(count: u32, minutes: f64) -> Rate {
    if minutes <= 0.0 {
        return Rate { count, minutes, per_min: None, upper95_per_min: None };
    }
    let upper = if count == 0 { 3.0 } else { count as f64 + 1.96 * (count as f64).sqrt() + 1.0 };
    Rate { count, minutes, per_min: Some(count as f64 / minutes), upper95_per_min: Some(upper / minutes) }
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Counts {
    pub moves: u32,
    pub left_clicks: u32,
    pub right_clicks: u32,
    pub drags: u32,
    pub scroll_lines: i32,
    pub gestures: u32,
    pub arm_changes: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SegmentReport {
    pub name: String,
    pub kind: String,
    pub frames: u32,
    pub hand_frames: u32,
    pub duration_ms: u64,
    /// Median and 95th percentile of the time between frames, and the mean frame rate.
    pub interval_p50_ms: Option<f64>,
    pub interval_p95_ms: Option<f64>,
    pub fps_mean: Option<f64>,
    pub counts: Counts,
    /// Cursor spread (px, radial standard deviation) after the first half second; only for "still" segments.
    pub jitter_px: Option<f64>,
    pub cursor_path_px: f64,
    /// Clicks in a segment that should have had none, per minute.
    pub false_clicks: Option<Rate>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ClickReport {
    pub intended: u32,
    pub hits: u32,
    pub misses: u32,
    /// Engine clicks inside "clicks" segments that matched no intended click.
    pub extra: u32,
    pub hit_rate: Option<f64>,
    pub error_p50_px: Option<f64>,
    pub error_p95_px: Option<f64>,
    pub error_max_px: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Report {
    pub frames: u32,
    pub duration_ms: u64,
    pub armed_at_end: bool,
    pub segments: Vec<SegmentReport>,
    pub clicks: Option<ClickReport>,
    /// False clicks over every "still" segment together.
    pub false_clicks_total: Option<Rate>,
}

struct Step {
    t: u64,
    has_hand: bool,
    cursor: (i32, i32),
    tracking: bool,
    actions: Vec<Action>,
    seg: usize,
}

fn to_hand(lm: &[[f64; 3]]) -> Hand {
    let mut h = [Pt::default(); 21];
    for (i, p) in lm.iter().enumerate().take(21) {
        h[i] = Pt { x: p[0], y: p[1], z: p[2] };
    }
    h
}

fn guess_kind(name: &str) -> String {
    let n = name.to_lowercase();
    let k = if n.starts_with("still") || n.contains("_still") || n.contains("idle") {
        "still"
    } else if n.contains("click") {
        "clicks"
    } else if n.contains("drag") {
        "drags"
    } else if n.contains("scroll") {
        "scroll"
    } else {
        "free"
    };
    k.to_string()
}

fn percentile(sorted: &[f64], q: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    Some(sorted[idx.min(sorted.len() - 1)])
}

/// Decide the segments: explicit list first, else the marks in the trace, else one segment for everything.
fn resolve_segments(frames: &[TraceFrame], opts: &Options) -> Vec<(String, String, u64, u64)> {
    let first = frames.first().map_or(0, |f| f.t);
    let last = frames.last().map_or(0, |f| f.t);
    // epoch -> trace ms offset from the first frame that carries an epoch time
    let offset = frames.iter().find_map(|f| f.epoch_ms.map(|e| e - f.t as f64));
    if !opts.segments.is_empty() {
        return opts
            .segments
            .iter()
            .filter_map(|s| {
                let conv = |ms: f64| -> Option<u64> {
                    if s.epoch {
                        offset.map(|o| (ms - o).max(0.0) as u64)
                    } else {
                        Some(ms.max(0.0) as u64)
                    }
                };
                let kind = if s.kind.is_empty() { guess_kind(&s.name) } else { s.kind.clone() };
                Some((s.name.clone(), kind, conv(s.start_ms)?, conv(s.end_ms)?))
            })
            .collect();
    }
    let marks: Vec<(u64, String)> = frames
        .iter()
        .filter_map(|f| if let Kind::Mark(m) = &f.kind { Some((f.t, m.clone())) } else { None })
        .collect();
    if marks.is_empty() {
        return vec![("all".to_string(), "free".to_string(), first, last)];
    }
    let mut out = Vec::new();
    for (i, (t, name)) in marks.iter().enumerate() {
        let end = marks.get(i + 1).map_or(last, |m| m.0);
        out.push((name.clone(), guess_kind(name), *t, end));
    }
    out
}

pub fn replay(frames: &[TraceFrame], opts: &Options) -> Report {
    let segs = resolve_segments(frames, opts);
    let mut cfg = Config::new(opts.screen);
    cfg.gestures = opts.gestures;
    let mut eng = Engine::new(cfg);
    if opts.armed {
        let _ = eng.set_armed(true, "replay");
        eng.seed_cursor((opts.screen.0 / 2.0) as i32, (opts.screen.1 / 2.0) as i32);
    }

    let seg_of = |t: u64| -> usize {
        segs.iter().position(|(_, _, a, b)| t >= *a && t <= *b).unwrap_or(usize::MAX)
    };

    let mut steps: Vec<Step> = Vec::new();
    for f in frames {
        let hand = match &f.kind {
            Kind::Mark(_) => continue,
            Kind::NoHand => None,
            Kind::Hand(lm) => Some(to_hand(lm)),
        };
        let (actions, snap) = eng.step(f.t, hand.as_ref());
        steps.push(Step {
            t: f.t,
            has_hand: hand.is_some(),
            cursor: snap.cursor,
            tracking: snap.tracking,
            actions,
            seg: seg_of(f.t),
        });
    }

    let mut reports = Vec::new();
    let mut total_false = 0u32;
    let mut still_minutes = 0.0;
    for (si, (name, kind, a, b)) in segs.iter().enumerate() {
        let mine: Vec<&Step> = steps.iter().filter(|s| s.seg == si).collect();
        let mut counts = Counts::default();
        for s in &mine {
            for act in &s.actions {
                match act {
                    Action::Move { .. } => counts.moves += 1,
                    Action::Click { button: Button::Left, .. } => counts.left_clicks += 1,
                    Action::Click { button: Button::Right, .. } => counts.right_clicks += 1,
                    Action::DragStart { .. } => counts.drags += 1,
                    Action::Scroll { lines } => counts.scroll_lines += *lines,
                    Action::Gesture(_) => counts.gestures += 1,
                    Action::ArmChanged { .. } => counts.arm_changes += 1,
                    _ => {}
                }
            }
        }
        let mut intervals: Vec<f64> = mine.windows(2).map(|w| (w[1].t - w[0].t) as f64).filter(|d| *d > 0.0 && *d < 1000.0).collect();
        intervals.sort_by(|x, y| x.partial_cmp(y).unwrap());
        let fps_mean = if intervals.is_empty() { None } else { Some(1000.0 * intervals.len() as f64 / intervals.iter().sum::<f64>()) };
        let duration_ms = b.saturating_sub(*a);
        let minutes = duration_ms as f64 / 60_000.0;

        // cursor path and (for still segments) spread after the first half second
        let mut path = 0.0;
        for w in mine.windows(2) {
            let dx = (w[1].cursor.0 - w[0].cursor.0) as f64;
            let dy = (w[1].cursor.1 - w[0].cursor.1) as f64;
            path += (dx * dx + dy * dy).sqrt();
        }
        let jitter = if kind == "still" {
            let pts: Vec<(f64, f64)> =
                mine.iter().filter(|s| s.tracking && s.t >= a + 500).map(|s| (s.cursor.0 as f64, s.cursor.1 as f64)).collect();
            if pts.len() >= 2 {
                let n = pts.len() as f64;
                let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
                let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
                let var = pts.iter().map(|p| (p.0 - mx).powi(2) + (p.1 - my).powi(2)).sum::<f64>() / n;
                Some(var.sqrt())
            } else {
                None
            }
        } else {
            None
        };
        let clicks_here = counts.left_clicks + counts.right_clicks;
        let false_clicks = if kind == "still" {
            total_false += clicks_here;
            still_minutes += minutes;
            Some(rate(clicks_here, minutes))
        } else {
            None
        };
        reports.push(SegmentReport {
            name: name.clone(),
            kind: kind.clone(),
            frames: mine.len() as u32,
            hand_frames: mine.iter().filter(|s| s.has_hand).count() as u32,
            duration_ms,
            interval_p50_ms: percentile(&intervals, 0.5),
            interval_p95_ms: percentile(&intervals, 0.95),
            fps_mean,
            counts,
            jitter_px: jitter,
            cursor_path_px: path,
            false_clicks,
        });
    }

    let clicks = if opts.truth.is_empty() { None } else { Some(score_clicks(&steps, &segs, frames, opts)) };
    Report {
        frames: steps.len() as u32,
        duration_ms: steps.last().map_or(0, |s| s.t) - steps.first().map_or(0, |s| s.t),
        armed_at_end: eng.is_armed(),
        segments: reports,
        clicks,
        false_clicks_total: if still_minutes > 0.0 { Some(rate(total_false, still_minutes)) } else { None },
    }
}

fn score_clicks(steps: &[Step], segs: &[(String, String, u64, u64)], frames: &[TraceFrame], opts: &Options) -> ClickReport {
    let offset = frames.iter().find_map(|f| f.epoch_ms.map(|e| e - f.t as f64));
    // every left click the engine made: (trace ms, x, y, in a "clicks" segment)
    let mut made: Vec<(f64, f64, f64, bool, bool)> = Vec::new(); // t, x, y, in_clicks_segment, matched
    for s in steps {
        for a in &s.actions {
            if let Action::Click { x, y, button: Button::Left } = a {
                let in_clicks = segs.get(s.seg).map_or(false, |g| g.1 == "clicks");
                made.push((s.t as f64, *x as f64, *y as f64, in_clicks, false));
            }
        }
    }
    let mut errors: Vec<f64> = Vec::new();
    let mut hits = 0u32;
    let mut misses = 0u32;
    for tr in &opts.truth {
        let tt = if tr.epoch { offset.map(|o| tr.t_ms - o) } else { Some(tr.t_ms) };
        let Some(tt) = tt else {
            misses += 1;
            continue;
        };
        let best = made
            .iter_mut()
            .filter(|c| !c.4 && (c.0 - tt).abs() <= opts.match_window_ms)
            .min_by(|a, b| (a.0 - tt).abs().partial_cmp(&(b.0 - tt).abs()).unwrap());
        match best {
            Some(c) => {
                c.4 = true;
                let e = ((c.1 - tr.x).powi(2) + (c.2 - tr.y).powi(2)).sqrt();
                errors.push(e);
                if e <= opts.hit_tol_px {
                    hits += 1;
                }
            }
            None => misses += 1,
        }
    }
    let extra = made.iter().filter(|c| c.3 && !c.4).count() as u32;
    errors.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let intended = opts.truth.len() as u32;
    ClickReport {
        intended,
        hits,
        misses,
        extra,
        hit_rate: if intended > 0 { Some(hits as f64 / intended as f64) } else { None },
        error_p50_px: percentile(&errors, 0.5),
        error_p95_px: percentile(&errors, 0.95),
        error_max_px: errors.last().copied(),
    }
}

fn f1(x: Option<f64>) -> String {
    x.map_or("-".to_string(), |v| format!("{v:.1}"))
}

/// Plain-text table of a report.
pub fn render(r: &Report) -> String {
    let mut s = String::new();
    s.push_str(&format!("frames {}  duration {:.1}s  armed at end: {}\n", r.frames, r.duration_ms as f64 / 1000.0, r.armed_at_end));
    s.push_str("segment            kind    frames hand  fps   p50ms p95ms  clicks(L/R) drags scroll gest  jitter  path_px  false/min(upper95)\n");
    for g in &r.segments {
        let fc = g.false_clicks.as_ref().map_or("-".to_string(), |f| {
            format!("{} / {}", f.per_min.map_or("-".into(), |v| format!("{v:.2}")), f.upper95_per_min.map_or("-".into(), |v| format!("{v:.2}")))
        });
        s.push_str(&format!(
            "{:<18} {:<7} {:>6} {:>4} {:>5} {:>5} {:>5}  {:>5}/{:<5} {:>5} {:>6} {:>4} {:>7} {:>8}  {}\n",
            g.name, g.kind, g.frames, g.hand_frames, f1(g.fps_mean), f1(g.interval_p50_ms), f1(g.interval_p95_ms),
            g.counts.left_clicks, g.counts.right_clicks, g.counts.drags, g.counts.scroll_lines, g.counts.gestures,
            f1(g.jitter_px), format!("{:.0}", g.cursor_path_px), fc
        ));
    }
    if let Some(c) = &r.clicks {
        s.push_str(&format!(
            "clicks: intended {}  hits {} ({}) misses {}  extra {}  error px p50 {} p95 {} max {}\n",
            c.intended, c.hits, c.hit_rate.map_or("-".into(), |h| format!("{:.0}%", h * 100.0)), c.misses, c.extra,
            f1(c.error_p50_px), f1(c.error_p95_px), f1(c.error_max_px)
        ));
    }
    if let Some(f) = &r.false_clicks_total {
        s.push_str(&format!(
            "false clicks while still: {} in {:.1} min = {} per min (95% upper bound {})\n",
            f.count, f.minutes, f.per_min.map_or("-".into(), |v| format!("{v:.2}")), f.upper95_per_min.map_or("-".into(), |v| format!("{v:.2}"))
        ));
    }
    s
}

/// Serialise a synthetic or recorded hand as one trace line (used by tests and by the golden-trace generator).
pub fn trace_line(t: u64, hand: Option<&Hand>, mark: Option<&str>) -> String {
    if let Some(m) = mark {
        return serde_json::json!({ "t": t, "mark": m }).to_string();
    }
    match hand {
        None => serde_json::json!({ "t": t, "lm": serde_json::Value::Null }).to_string(),
        Some(h) => {
            let pts: Vec<[f64; 3]> = h.iter().map(|p| [(p.x * 1e4).round() / 1e4, (p.y * 1e4).round() / 1e4, (p.z * 1e4).round() / 1e4]).collect();
            serde_json::json!({ "t": t, "lm": pts }).to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hand::pose::fixtures::{hand, palm};

    const STEP: u64 = 33;

    /// Builds a trace from (hand, duration) pieces exactly like the engine tests drive the engine.
    struct Rec {
        t: u64,
        lines: Vec<String>,
    }
    impl Rec {
        fn new() -> Self {
            Self { t: 1000, lines: vec![] }
        }
        fn mark(&mut self, name: &str) {
            self.lines.push(trace_line(self.t, None, Some(name)));
        }
        fn hold(&mut self, h: &Hand, ms: u64) {
            for _ in 0..(ms / STEP + 1) {
                self.lines.push(trace_line(self.t, Some(h), None));
                self.t += STEP;
            }
        }
        fn gone(&mut self, ms: u64) {
            for _ in 0..(ms / STEP + 1) {
                self.lines.push(trace_line(self.t, None, None));
                self.t += STEP;
            }
        }
        fn click(&mut self) {
            self.hold(&palm(), 200);
            self.hold(&hand([true; 4], true), 100);
            let mut opening = palm();
            opening[4] = Pt { x: 0.50, y: 0.50, z: 0.0 };
            self.hold(&opening, 100);
            self.hold(&palm(), 100);
        }
        fn text(&self) -> String {
            self.lines.join("\n")
        }
    }

    fn run(rec: &Rec, opts: &Options) -> Report {
        replay(&parse_trace(&rec.text()).unwrap(), opts)
    }

    #[test]
    fn a_still_hand_makes_no_clicks_and_almost_no_jitter() {
        let mut r = Rec::new();
        r.mark("still_hand");
        r.hold(&palm(), 4000);
        let rep = run(&r, &Options::new((1920.0, 1080.0)));
        let g = &rep.segments[0];
        assert_eq!(g.kind, "still");
        assert_eq!(g.counts.left_clicks + g.counts.right_clicks, 0);
        assert!(g.jitter_px.unwrap() < 2.0, "a motionless synthetic hand must not move the cursor: {:?}", g.jitter_px);
        let f = rep.false_clicks_total.unwrap();
        assert_eq!(f.count, 0);
        assert!(f.upper95_per_min.unwrap() > 0.0, "zero events still has an upper bound");
    }

    #[test]
    fn a_click_is_counted_and_scored_against_its_target() {
        let mut r = Rec::new();
        r.mark("b_clicks");
        r.click();
        r.click();
        let frames = parse_trace(&r.text()).unwrap();
        // first pass: no truth, just count
        let rep = replay(&frames, &Options::new((1920.0, 1080.0)));
        assert_eq!(rep.segments[0].counts.left_clicks, 2, "{:?}", rep.segments[0]);
        // where did the first click land? (screen centre, since the hand did not move)
        let mut o = Options::new((1920.0, 1080.0));
        o.truth = vec![
            Truth { t_ms: 1000.0 + 300.0, x: 960.0, y: 540.0, epoch: false },
            Truth { t_ms: 1000.0 + 1100.0, x: 960.0, y: 540.0, epoch: false },
            Truth { t_ms: 9_000.0, x: 100.0, y: 100.0, epoch: false },
        ];
        let rep = replay(&frames, &o);
        let c = rep.clicks.unwrap();
        assert_eq!(c.intended, 3);
        assert_eq!(c.hits, 2, "{c:?}");
        assert_eq!(c.misses, 1, "a target nobody clicked is a miss: {c:?}");
        assert_eq!(c.extra, 0);
        assert!(c.error_max_px.unwrap() <= 10.0);
    }

    #[test]
    fn a_click_in_a_still_segment_is_a_false_click_with_a_rate() {
        let mut r = Rec::new();
        r.mark("still_hand");
        r.click();
        let rep = run(&r, &Options::new((1920.0, 1080.0)));
        let f = rep.false_clicks_total.unwrap();
        assert_eq!(f.count, 1);
        assert!(f.per_min.unwrap() > 0.0);
        assert!(f.upper95_per_min.unwrap() > f.per_min.unwrap());
    }

    #[test]
    fn replay_is_deterministic() {
        let mut r = Rec::new();
        r.mark("b_clicks");
        r.click();
        r.gone(800);
        r.click();
        let o = Options::new((1920.0, 1080.0));
        assert_eq!(run(&r, &o), run(&r, &o));
    }

    #[test]
    fn the_trace_parser_names_a_bad_line_but_forgives_a_cut_off_last_line() {
        let good = trace_line(1, Some(&palm()), None);
        assert!(parse_trace(&format!("{good}\nnot json\n{good}")).unwrap_err().contains("line 2"));
        let cut = &good[..good.len() / 2];
        assert_eq!(parse_trace(&format!("{good}\n{cut}")).unwrap().len(), 1, "a half-written last line is dropped");
        assert!(parse_trace(&format!("{{\"t\":1,\"lm\":[[0,0,0]]}}\n{good}")).is_err(), "wrong landmark count is an error");
        assert_eq!(parse_trace("{\"t\":5,\"lm\":null}").unwrap()[0].kind, Kind::NoHand);
    }

    #[test]
    fn segments_can_come_from_epoch_times() {
        let mut lines = Vec::new();
        for i in 0..40u64 {
            let line = serde_json::json!({ "t": 1000 + i * 33, "ts": 5_000_000.0 + (i * 33) as f64, "lm": palm().iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>() });
            lines.push(line.to_string());
        }
        let frames = parse_trace(&lines.join("\n")).unwrap();
        let mut o = Options::new((1920.0, 1080.0));
        o.segments = vec![Segment { name: "still_a".into(), start_ms: 5_000_000.0, end_ms: 5_000_600.0, epoch: true, kind: String::new() }];
        let rep = replay(&frames, &o);
        assert_eq!(rep.segments[0].kind, "still");
        assert!(rep.segments[0].frames > 10 && rep.segments[0].frames < 25, "{}", rep.segments[0].frames);
    }

    #[test]
    fn rates_have_an_upper_bound_and_no_division_by_zero() {
        assert_eq!(rate(0, 0.0).per_min, None);
        let z = rate(0, 2.0);
        assert_eq!(z.per_min, Some(0.0));
        assert_eq!(z.upper95_per_min, Some(1.5), "rule of three: 3 / 2 minutes");
        assert!(rate(4, 2.0).upper95_per_min.unwrap() > 2.0);
    }

    #[test]
    fn the_report_renders_every_segment_and_the_totals() {
        let mut r = Rec::new();
        r.mark("still_hand");
        r.hold(&palm(), 1500);
        r.mark("b_clicks");
        r.click();
        let text = render(&run(&r, &Options::new((1920.0, 1080.0))));
        assert!(text.contains("still_hand") && text.contains("b_clicks") && text.contains("false clicks while still"), "{text}");
    }

    // ── Golden traces ───────────────────────────────────────────────────────────────────────────────────────────────
    // Every `tests/fixtures/hand/<name>.jsonl` is replayed and checked against `<name>.expect.json`. Real recordings from
    // the owner (handTrace=true) can be dropped in next to a hand-written expectation file; nothing else needs changing.

    #[derive(Deserialize)]
    struct SegExpect {
        name: String,
        left_clicks: Option<u32>,
        right_clicks: Option<u32>,
        drags: Option<u32>,
        max_clicks: Option<u32>,
        jitter_max_px: Option<f64>,
    }
    #[derive(Deserialize)]
    struct Expect {
        screen: [f64; 2],
        #[serde(default)]
        segments: Vec<SegExpect>,
    }

    fn fixture_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("hand")
    }

    fn synthetic() -> Rec {
        let mut r = Rec::new();
        r.mark("still_hand");
        r.hold(&palm(), 3000);
        r.mark("b_clicks");
        r.click();
        r.click();
        r.click();
        r.mark("still_after");
        r.hold(&palm(), 2000);
        r
    }

    /// Regenerates the synthetic golden trace: `cargo test --lib hand_eval -- --ignored write_synthetic_golden`.
    #[test]
    #[ignore]
    fn write_synthetic_golden() {
        let dir = fixture_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("synthetic-clicks.jsonl"), synthetic().text() + "
").unwrap();
        std::fs::write(
            dir.join("synthetic-clicks.expect.json"),
            r#"{"screen":[1920,1080],"segments":[{"name":"still_hand","max_clicks":0,"jitter_max_px":2.0},{"name":"b_clicks","left_clicks":3,"right_clicks":0,"drags":0},{"name":"still_after","max_clicks":0,"jitter_max_px":2.0}]}"#,
        )
        .unwrap();
    }

    #[test]
    fn every_golden_trace_replays_to_its_expected_numbers() {
        let dir = fixture_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        let mut checked = 0;
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("jsonl") {
                continue;
            }
            let expect_path = path.with_extension("expect.json");
            let expect: Expect = serde_json::from_str(&std::fs::read_to_string(&expect_path).unwrap_or_else(|_| panic!("{} needs {}", path.display(), expect_path.display())))
                .unwrap_or_else(|e| panic!("{}: {e}", expect_path.display()));
            let frames = parse_trace(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let rep = replay(&frames, &Options::new((expect.screen[0], expect.screen[1])));
            for want in &expect.segments {
                let got = rep.segments.iter().find(|g| g.name == want.name).unwrap_or_else(|| panic!("{}: no segment {}", path.display(), want.name));
                let who = format!("{} / {}", path.file_name().unwrap().to_string_lossy(), want.name);
                if let Some(n) = want.left_clicks { assert_eq!(got.counts.left_clicks, n, "{who} left clicks"); }
                if let Some(n) = want.right_clicks { assert_eq!(got.counts.right_clicks, n, "{who} right clicks"); }
                if let Some(n) = want.drags { assert_eq!(got.counts.drags, n, "{who} drags"); }
                if let Some(n) = want.max_clicks { assert!(got.counts.left_clicks + got.counts.right_clicks <= n, "{who} clicks"); }
                if let Some(j) = want.jitter_max_px { assert!(got.jitter_px.map_or(true, |x| x <= j), "{who} jitter {:?} > {j}", got.jitter_px); }
            }
            checked += 1;
        }
        eprintln!("golden hand traces checked: {checked}");
    }
}
