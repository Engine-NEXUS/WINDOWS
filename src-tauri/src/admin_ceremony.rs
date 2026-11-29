//! The Administrator ceremony: voice AND face, nothing else (owner decision 2026-11-22, docs/features/143).
//!
//! Rules, all enforced here and tested below:
//! * both factors must pass, from native evidence, inside one short window (AND, never OR);
//! * a factor that is missing, stale or unavailable fails closed;
//! * every refusal looks the same from outside (no "voice matched but face did not");
//! * 3 failures in a row lock the ceremony for 15 minutes, 10 in a day disable it until it is re-enabled;
//! * the only way to open an Administrator session is a [`BothFactors`] value, and the only code that
//!   can build one is [`evaluate`].
//!
//! The face side has no verifier in the app yet (`FaceEvidence::Unavailable`), so today the ceremony can
//! only answer "not set up" or refuse. It cannot open a session until a real face verifier exists.

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Voice and face must both have been measured within this long of each other.
pub(crate) const EVIDENCE_WINDOW: Duration = Duration::from_secs(10);
const LOCK_AFTER_CONSECUTIVE: usize = 3;
const LOCK_FOR: Duration = Duration::from_secs(15 * 60);
const DISABLE_AFTER_PER_DAY: usize = 10;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const VOICE_TTL: Duration = Duration::from_secs(60);
const MAX_VOICE_ENTRIES: usize = 8;

#[derive(Debug, Clone, Copy)]
pub(crate) struct VoiceEvidence {
    pub verified: bool,
    pub score: f32,
    pub at: Instant,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum FaceEvidence {
    /// No face verifier or no enrolled face template on this device.
    Unavailable,
    Checked { matched: bool, live: bool, at: Instant },
}

/// Proof that both factors passed together. Cannot be built outside [`evaluate`].
#[derive(Debug)]
pub(crate) struct BothFactors { _private: () }

#[derive(Debug)]
pub(crate) enum Verdict {
    Opened(BothFactors),
    /// The device cannot run the ceremony (no face verifier / template). Says nothing about the speaker.
    NotSetUp,
    /// Any other outcome. The reason is for the local log only, never spoken or shown.
    Refused(&'static str),
}

pub(crate) fn evaluate(voice: Option<VoiceEvidence>, face: FaceEvidence, now: Instant) -> Verdict {
    let FaceEvidence::Checked { matched, live, at: face_at } = face else { return Verdict::NotSetUp };
    let Some(voice) = voice else { return Verdict::Refused("no_voice_evidence") };
    if !voice.verified { return Verdict::Refused("voice_not_verified"); }
    if !matched { return Verdict::Refused("face_not_matched"); }
    if !live { return Verdict::Refused("face_not_live"); }
    let gap = if voice.at > face_at { voice.at - face_at } else { face_at - voice.at };
    if gap > EVIDENCE_WINDOW { return Verdict::Refused("evidence_not_simultaneous"); }
    if now.saturating_duration_since(voice.at.min(face_at)) > EVIDENCE_WINDOW * 2 {
        return Verdict::Refused("evidence_stale");
    }
    Verdict::Opened(BothFactors { _private: () })
}

/// Failure bookkeeping. Pure: the caller passes the clock.
#[derive(Default)]
pub(crate) struct Attempts {
    consecutive: usize,
    locked_until: Option<Instant>,
    failures_today: VecDeque<Instant>,
    disabled: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Gate { Open, Locked, Disabled }

impl Attempts {
    pub(crate) fn gate(&mut self, now: Instant) -> Gate {
        if self.disabled { return Gate::Disabled; }
        match self.locked_until {
            Some(until) if now < until => Gate::Locked,
            Some(_) => { self.locked_until = None; Gate::Open }
            None => Gate::Open,
        }
    }

    pub(crate) fn failure(&mut self, now: Instant) {
        self.failures_today.retain(|t| now.saturating_duration_since(*t) < DAY);
        self.failures_today.push_back(now);
        self.consecutive += 1;
        if self.consecutive >= LOCK_AFTER_CONSECUTIVE { self.locked_until = Some(now + LOCK_FOR); self.consecutive = 0; }
        if self.failures_today.len() >= DISABLE_AFTER_PER_DAY { self.disabled = true; }
    }

    pub(crate) fn success(&mut self) { self.consecutive = 0; self.locked_until = None; }
}

static ATTEMPTS: Lazy<Mutex<Attempts>> = Lazy::new(|| Mutex::new(Attempts::default()));

/// Native voice measurements, keyed by capture session. Only the Rust microphone path writes here.
static VOICE: Lazy<Mutex<VecDeque<(u64, VoiceEvidence)>>> = Lazy::new(|| Mutex::new(VecDeque::new()));

pub(crate) fn register_voice(session: u64, verified: bool, score: f32) {
    if session == 0 { return; }
    let now = Instant::now();
    let mut q = VOICE.lock();
    q.retain(|(_, e)| now.saturating_duration_since(e.at) < VOICE_TTL);
    q.push_back((session, VoiceEvidence { verified, score, at: now }));
    while q.len() > MAX_VOICE_ENTRIES { q.pop_front(); }
}

fn take_voice(session: u64) -> Option<VoiceEvidence> {
    let now = Instant::now();
    let mut q = VOICE.lock();
    q.retain(|(_, e)| now.saturating_duration_since(e.at) < VOICE_TTL);
    let i = q.iter().position(|(s, _)| *s == session)?;
    q.remove(i).map(|(_, e)| e)
}

/// What the stage shows. Same phases for every outcome except the last one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase { Scanning, Pass, Fail }

fn emit<R: tauri::Runtime>(app: &tauri::AppHandle<R>, phase: Phase) {
    use tauri::Emitter;
    let _ = app.emit("admin:ceremony", serde_json::json!({ "phase": phase }));
}

/// Raw numbers from the face verifier (embedding similarity to the enrolled template, liveness score).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FaceScores { pub similarity: f32, pub liveness: f32 }

/// UNMEASURED starting values (OpenCV's published SFace cosine cut-off, and a high liveness bar). They must be
/// replaced by values picked on the owner's own capture data (scripts/capture_admin_trials.py) before this is relied on.
const FACE_SIMILARITY_MIN: f32 = 0.363;
const FACE_LIVENESS_MIN: f32 = 0.90;

impl FaceEvidence {
    pub(crate) fn from_scores(scores: Option<FaceScores>, at: Instant) -> FaceEvidence {
        match scores {
            None => FaceEvidence::Unavailable,
            Some(s) if !s.similarity.is_finite() || !s.liveness.is_finite() => FaceEvidence::Checked { matched: false, live: false, at },
            Some(s) => FaceEvidence::Checked { matched: s.similarity >= FACE_SIMILARITY_MIN, live: s.liveness >= FACE_LIVENESS_MIN, at },
        }
    }
}

/// Face scores for this ceremony. There is no face verifier in the app yet, so there are none: the ceremony
/// reports "not set up" rather than guessing.
fn face_scores() -> Option<FaceScores> { None }

fn face_evidence() -> FaceEvidence { FaceEvidence::from_scores(face_scores(), Instant::now()) }

pub(crate) enum Outcome { Welcome, NotSetUp, Refused, Locked }

/// Run the ceremony for one captured "begin session" turn.
pub(crate) fn begin<R: tauri::Runtime>(app: &tauri::AppHandle<R>, session: u64) -> Outcome {
    let now = Instant::now();
    match ATTEMPTS.lock().gate(now) {
        Gate::Locked | Gate::Disabled => { tracing::warn!("[ADMIN] ceremony locked"); return Outcome::Locked; }
        Gate::Open => {}
    }
    let face = face_evidence();
    if matches!(face, FaceEvidence::Unavailable) {
        tracing::info!("[ADMIN] ceremony not set up (no face verifier)");
        return Outcome::NotSetUp;
    }
    emit(app, Phase::Scanning);
    let voice = take_voice(session);
    tracing::info!("[ADMIN] voice verified={:?} score={:?}", voice.map(|v| v.verified), voice.map(|v| v.score));
    match evaluate(voice, face, now) {
        Verdict::Opened(proof) => {
            ATTEMPTS.lock().success();
            crate::admin_privilege::open_session(&proof);
            emit(app, Phase::Pass);
            Outcome::Welcome
        }
        Verdict::NotSetUp => Outcome::NotSetUp,
        Verdict::Refused(why) => {
            tracing::info!("[ADMIN] refused: {why}");
            ATTEMPTS.lock().failure(Instant::now());
            emit(app, Phase::Fail);
            Outcome::Refused
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(ok: bool, at: Instant) -> Option<VoiceEvidence> { Some(VoiceEvidence { verified: ok, score: 0.9, at }) }
    fn f(matched: bool, live: bool, at: Instant) -> FaceEvidence { FaceEvidence::Checked { matched, live, at } }
    fn opened(x: Verdict) -> bool { matches!(x, Verdict::Opened(_)) }

    #[test]
    fn only_both_factors_open() {
        let t = Instant::now();
        assert!(opened(evaluate(v(true, t), f(true, true, t), t)));
        assert!(!opened(evaluate(v(true, t), f(false, true, t), t)), "voice alone must never open");
        assert!(!opened(evaluate(v(false, t), f(true, true, t), t)), "face alone must never open");
        assert!(!opened(evaluate(v(false, t), f(false, true, t), t)));
    }

    #[test]
    fn a_photo_that_matches_but_is_not_live_is_refused() {
        let t = Instant::now();
        assert!(!opened(evaluate(v(true, t), f(true, false, t), t)));
    }

    #[test]
    fn missing_voice_evidence_fails_closed() {
        let t = Instant::now();
        assert!(!opened(evaluate(None, f(true, true, t), t)));
    }

    #[test]
    fn face_scores_become_evidence_with_both_bars() {
        let t = Instant::now();
        let ev = |sim, live| FaceEvidence::from_scores(Some(FaceScores { similarity: sim, liveness: live }), t);
        assert!(opened(evaluate(v(true, t), ev(0.8, 0.99), t)));
        assert!(!opened(evaluate(v(true, t), ev(0.1, 0.99), t)), "wrong face");
        assert!(!opened(evaluate(v(true, t), ev(0.8, 0.2), t)), "flat photo");
        assert!(!opened(evaluate(v(true, t), ev(f32::NAN, 0.99), t)), "NaN must fail closed");
        assert!(matches!(FaceEvidence::from_scores(None, t), FaceEvidence::Unavailable));
    }

    #[test]
    fn unavailable_face_never_opens_and_says_not_set_up() {
        let t = Instant::now();
        assert!(matches!(evaluate(v(true, t), FaceEvidence::Unavailable, t), Verdict::NotSetUp));
    }

    #[test]
    fn evidence_must_be_simultaneous() {
        let t = Instant::now();
        let later = t + EVIDENCE_WINDOW + Duration::from_secs(1);
        assert!(!opened(evaluate(v(true, t), f(true, true, later), later)));
        assert!(opened(evaluate(v(true, t), f(true, true, t + Duration::from_secs(5)), t + Duration::from_secs(5))));
    }

    #[test]
    fn three_failures_lock_for_fifteen_minutes() {
        let t = Instant::now();
        let mut a = Attempts::default();
        a.failure(t); a.failure(t);
        assert_eq!(a.gate(t), Gate::Open);
        a.failure(t);
        assert_eq!(a.gate(t), Gate::Locked);
        assert_eq!(a.gate(t + LOCK_FOR - Duration::from_secs(1)), Gate::Locked);
        assert_eq!(a.gate(t + LOCK_FOR), Gate::Open);
    }

    #[test]
    fn a_success_resets_the_streak() {
        let t = Instant::now();
        let mut a = Attempts::default();
        a.failure(t); a.failure(t); a.success(); a.failure(t); a.failure(t);
        assert_eq!(a.gate(t), Gate::Open);
    }

    #[test]
    fn ten_failures_in_a_day_disable_until_reenabled() {
        let mut t = Instant::now();
        let mut a = Attempts::default();
        for _ in 0..DISABLE_AFTER_PER_DAY { a.failure(t); t += LOCK_FOR + Duration::from_secs(1); }
        assert_eq!(a.gate(t), Gate::Disabled);
        a.success();
        assert_eq!(a.gate(t), Gate::Disabled, "a later success must not undo the disable");
    }

    #[test]
    fn voice_evidence_is_one_use_and_session_bound() {
        register_voice(0, true, 0.9);
        assert!(take_voice(0).is_none());
        register_voice(4242, true, 0.9);
        assert!(take_voice(4243).is_none());
        assert!(take_voice(4242).is_some());
        assert!(take_voice(4242).is_none());
    }
}
