//! Ghostwriter session — a persistent dictation room, not a transaction.
//!
//! Entered explicitly ("ghostwriter", "take a letter"), stays open across
//! turns: dictation appends ink, allowlisted commands act
//! (`send it`, `scratch that`, `change X to Y`, `read it back`, `discard`).
//! Everything else is text — even "can u send it to me".
//!
//! Mic rule: the mic is always hot; this flag only changes ROUTING.
//! While a session is active, every transcript goes to `handle_turn`
//! instead of the normal parse pipeline. If the session lapses (timeout),
//! the user re-calls NEXUS and the draft is still here for resume.
//!
//! No auto-execution, no countdowns: the draft sits visible in the sidebar
//! until an explicit send. The draft IS the undo state.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Idle expiry: 45 seconds of silence ends the session as "done" (the draft is parked, not thrown away, and comes
/// back when the room is opened again within `PARK_KEEP`).
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(45);
/// How long a finished session's draft is kept for a re-entry.
const PARK_KEEP: Duration = Duration::from_secs(30 * 60);

/// A Ghostwriter session: who we're writing to, on which channel, and the ink.
#[derive(Debug, Clone)]
pub struct GhostSession {
    pub contact: Option<String>,
    #[allow(dead_code)]
    pub channel: String,
    pub draft: String,
    pub last_active: Instant,
}

impl GhostSession {
    fn touch(&mut self) {
        self.last_active = Instant::now();
    }

    fn expired(&self) -> bool {
        self.last_active.elapsed() > SESSION_IDLE_TIMEOUT
    }
}

static SESSION: Mutex<Option<GhostSession>> = Mutex::new(None);
/// The last finished session (said "done" or went quiet), kept so its draft is not lost. Lock order: SESSION then PARKED.
static PARKED: Mutex<Option<(GhostSession, Instant)>> = Mutex::new(None);

/// Park a finished session's draft (an empty page is not worth keeping).
fn park(s: GhostSession) {
    if !s.draft.trim().is_empty() {
        *PARKED.lock().unwrap() = Some((s, Instant::now()));
    }
}

/// Is a live (unexpired) session active? Expired sessions are reaped here.
pub fn is_active() -> bool {
    let mut guard = SESSION.lock().unwrap();
    if let Some(s) = guard.as_ref() {
        if s.expired() {
            if let Some(old) = guard.take() {
                park(old);
            }
            return false;
        }
        return true;
    }
    false
}

/// Enter (or re-enter) the room. Keeps an existing draft on resume.
pub fn enter(contact: Option<String>) -> String {
    let mut guard = SESSION.lock().unwrap();
    if let Some(s) = guard.as_mut() {
        // Resume: keep the ink, refresh the clock, adopt a new target.
        if contact.is_some() {
            s.contact = contact.clone();
        }
        s.touch();
        let draft_note = if s.draft.trim().is_empty() {
            "blank page"
        } else {
            "your draft is still here"
        };
        match &s.contact {
            Some(c) => format!("Ghostwriter open for {c}, sir — {draft_note}."),
            None => format!("Ghostwriter open, sir — {draft_note}. Who is this for?"),
        }
    } else {
        // A session that just ended with "done" (or went quiet) gives its draft back instead of a blank page.
        let parked = PARKED.lock().unwrap().take().filter(|(_, at)| at.elapsed() < PARK_KEEP).map(|(mut old, _)| {
            if contact.is_some() {
                old.contact = contact.clone();
            }
            old.touch();
            old
        });
        if let Some(old) = parked {
            let who = old.contact.clone();
            *guard = Some(old);
            return match who {
                Some(c) => format!("Ghostwriter open for {c}, sir — your draft is still here."),
                None => "Ghostwriter open, sir — your draft is still here. Who is this for?".to_string(),
            };
        }
        *guard = Some(GhostSession {
            contact: contact.clone(),
            channel: "whatsapp".to_string(),
            draft: String::new(),
            last_active: Instant::now(),
        });
        match contact {
            Some(c) => format!("Ghostwriter open for {c}, sir — speak, and I'll write."),
            None => "Ghostwriter open, sir — who is this for?".to_string(),
        }
    }
}

/// Leave the room. Draft is dropped on explicit discard/exit.
pub fn exit() -> String {
    *SESSION.lock().unwrap() = None;
    *PARKED.lock().unwrap() = None;
    "Ghostwriter closed, sir.".to_string()
}

/// "Done": close the room and keep the page exactly as it is (nothing is discarded, nothing is sent). Opening the room
/// again within `PARK_KEEP` brings the draft back.
pub fn finish() -> String {
    if let Some(s) = SESSION.lock().unwrap().take() {
        park(s);
    }
    "Done, sir.".to_string()
}

/// True once, when a live session has been quiet past the idle limit: it is finished the same way as "done".
pub fn take_idle_finish() -> bool {
    let mut guard = SESSION.lock().unwrap();
    let expired = guard.as_ref().map_or(false, |s| s.expired());
    if expired {
        if let Some(old) = guard.take() {
            park(old);
        }
    }
    expired
}

/// Clear the ink but stay in the room (after a send — ready for the
/// next dictation). Contact and clock are preserved.
pub fn clear_draft() {
    if let Some(s) = SESSION.lock().unwrap().as_mut() {
        s.draft.clear();
        s.touch();
    }
}

/// Outcome of one in-session turn.
#[derive(Debug, Clone, PartialEq)]
pub enum TurnOutcome {
    /// Ink appended; string is the full draft (for the sidebar card).
    Dictated(String),
    /// A command was handled; string is the spoken reply.
    Replied(String),
    /// Draft + contact complete — ready for the gated send path.
    SendReady { contact: String, message: String },
    /// Session ended; string is the spoken reply.
    Exited(String),
}

/// Allowlisted commands. Everything else is ink — including sentences
/// containing "send".
fn match_command(text: &str) -> Option<TurnOutcome> {
    // STT adds punctuation ("Done."); compare the words.
    let t = text.trim().to_lowercase();
    let t = t.trim_end_matches(['.', ',', '!', '?']).trim().to_string();

    // "Done" family: close the room and keep the page as it is. Whole utterance only, so a draft line that merely
    // contains these words ("I am not done yet") stays ink.
    let bare = {
        let mut w: Vec<&str> = t
            .split_whitespace()
            .map(|x| x.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
            .filter(|x| !x.is_empty())
            .collect();
        while w.first().map_or(false, |x| matches!(*x, "ok" | "okay" | "nexus" | "yeah" | "so" | "right" | "alright")) {
            w.remove(0);
        }
        while w.last().map_or(false, |x| matches!(*x, "please" | "now" | "nexus" | "sir")) {
            w.pop();
        }
        w.join(" ")
    };
    if ["done", "i'm done", "i am done", "we're done", "we are done", "all done", "that's it", "that is it", "that's all", "that is all",
        "finished", "i'm finished", "i am finished", "finish", "finish writing", "done writing", "close it", "close this"]
        .contains(&bare.as_str())
    {
        return Some(TurnOutcome::Exited(finish()));
    }

    // Exit doors — every sayable form of leaving the room.
    if ["discard", "forget it", "command mode", "close ghostwriter", "exit ghostwriter",
        "exit the mode", "exit mode", "exit ghost mode", "stop ghost mode",
        "stop ghostwriter", "quit ghostwriter", "turn off ghostwriter",
        "close ghost mode", "leave ghostwriter"]
        .iter()
        .any(|p| t == *p || t.ends_with(&format!(" {p}")))
    {
        return Some(TurnOutcome::Exited(exit()));
    }
    // Send doors (filler-tolerant): "send it", "ok send it", "shoot it".
    let stripped = t
        .strip_prefix("ok ")
        .or_else(|| t.strip_prefix("yeah "))
        .or_else(|| t.strip_prefix("perfect "))
        .or_else(|| t.strip_prefix("so "))
        .unwrap_or(&t);
    if ["send it", "shoot it", "fire it off", "send the message"].contains(&stripped) {
        let guard = SESSION.lock().unwrap();
        let s = guard.as_ref()?;
        if s.draft.trim().is_empty() {
            return Some(TurnOutcome::Replied(
                "Nothing written yet, sir — dictate first.".to_string(),
            ));
        }
        match &s.contact {
            Some(c) => {
                return Some(TurnOutcome::SendReady {
                    contact: c.clone(),
                    message: s.draft.trim().to_string(),
                })
            }
            None => {
                return Some(TurnOutcome::Replied(
                    "Who should I send this to, sir?".to_string(),
                ))
            }
        }
    }
    // Read-back borrows Echo's voice.
    if t == "read it back" || t == "echo" || t == "read that back" {
        let guard = SESSION.lock().unwrap();
        let draft = guard.as_ref().map(|s| s.draft.trim().to_string()).unwrap_or_default();
        if draft.is_empty() {
            return Some(TurnOutcome::Replied("The page is blank, sir.".to_string()));
        }
        return Some(TurnOutcome::Replied(draft));
    }
    // Scratch last chunk.
    if t == "scratch that" || t == "delete that" || t == "undo that" {
        let mut guard = SESSION.lock().unwrap();
        if let Some(s) = guard.as_mut() {
            s.draft = pop_last_sentence(&s.draft);
            s.touch();
            if s.draft.trim().is_empty() {
                return Some(TurnOutcome::Replied("Scratched, sir — blank page.".to_string()));
            }
            return Some(TurnOutcome::Dictated(s.draft.clone()));
        }
    }
    // In-place edit: "change X to Y".
    if let Some(rest) = t.strip_prefix("change ") {
        if let Some(pos) = rest.find(" to ") {
            let (from, to) = (rest[..pos].trim(), rest[pos + 4..].trim());
            if !from.is_empty() && !to.is_empty() {
                let mut guard = SESSION.lock().unwrap();
                if let Some(s) = guard.as_mut() {
                    if s.draft.contains(from) {
                        s.draft = s.draft.replacen(from, to, 1);
                        s.touch();
                        return Some(TurnOutcome::Dictated(s.draft.clone()));
                    }
                    return Some(TurnOutcome::Replied(format!(
                        "I don't see '{from}' on the page, sir."
                    )));
                }
            }
        }
    }
    // Retarget mid-session: "now one to dad", "switch to mom", "this is for X".
    for prefix in ["now one to ", "switch to ", "this is for ", "write to "] {
        if let Some(who) = t.strip_prefix(prefix) {
            let who = who.trim();
            if !who.is_empty() {
                let mut guard = SESSION.lock().unwrap();
                if let Some(s) = guard.as_mut() {
                    s.contact = Some(who.to_string());
                    s.touch();
                    return Some(TurnOutcome::Replied(format!(
                        "Switched to {who}, sir — draft kept."
                    )));
                }
            }
        }
    }
    None
}

/// Handle one transcript while a session is active.
/// Commands act; everything else becomes ink.
pub fn handle_turn(text: &str) -> TurnOutcome {
    if !is_active() {
        return TurnOutcome::Replied("Ghostwriter isn't open, sir.".to_string());
    }
    if let Some(outcome) = match_command(text) {
        return outcome;
    }
    // Ink: append with spacing + sentence capitalization.
    // Re-check under the lock: another thread (or match_command) may have
    // exited the session between the is_active() check above and here.
    // An expect() here would panic → panic="abort" kills the whole app.
    let mut guard = SESSION.lock().unwrap();
    let Some(s) = guard.as_mut() else {
        return TurnOutcome::Replied("Ghostwriter isn't open, sir.".to_string());
    };
    let piece = text.trim();
    if !piece.is_empty() {
        if s.draft.trim().is_empty() {
            s.draft = capitalize_first(piece);
        } else {
            s.draft.push(' ');
            s.draft.push_str(&capitalize_first(piece));
        }
    }
    s.touch();
    TurnOutcome::Dictated(s.draft.clone())
}

/// Current draft + contact for the sidebar card. None when no session.
pub fn card_state() -> Option<(Option<String>, String)> {
    SESSION
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| (s.contact.clone(), s.draft.clone()))
}

/// Drop the last sentence-ish chunk (split on . ! ? or fallback: last 8 words).
fn pop_last_sentence(draft: &str) -> String {
    let t = draft.trim();
    for sep in ['.', '!', '?'] {
        if let Some(pos) = t.rfind(sep) {
            let kept = t[..=pos].trim().to_string();
            // If the separator is the very end, drop that whole sentence:
            // find the previous one.
            if kept.len() == t.len() {
                let before = t[..pos].trim();
                if let Some(p2) = before.rfind(['.', '!', '?']) {
                    return t[..=p2].trim().to_string();
                }
                return String::new();
            }
            return kept;
        }
    }
    // No sentence punctuation: drop the last 8 words.
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() <= 8 {
        return String::new();
    }
    words[..words.len() - 8].join(" ")
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests share the process-wide SESSION static and run in parallel
    /// threads — serialize them or they poison each other's mutex.
    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fresh(contact: Option<&str>) {
        *SESSION.lock().unwrap() = None;
        *PARKED.lock().unwrap() = None;
        enter(contact.map(|s| s.to_string()));
    }

    #[test]
    fn dictate_appends_ink() {
        let _g = TEST_LOCK.lock().unwrap();
        fresh(Some("mom"));
        assert!(matches!(handle_turn("I miss you"), TurnOutcome::Dictated(_)));
        match handle_turn("hope you are well") {
            TurnOutcome::Dictated(d) => {
                assert!(d.contains("I miss you") && d.contains("Hope you are well"));
            }
            other => panic!("expected Dictated, got {other:?}"),
        }
        *SESSION.lock().unwrap() = None;
    }

    #[test]
    fn send_phrase_inside_dictation_is_ink() {
        let _g = TEST_LOCK.lock().unwrap();
        fresh(Some("mom"));
        match handle_turn("can u send it to me tomorrow") {
            TurnOutcome::Dictated(d) => assert!(d.contains("send it to me")),
            other => panic!("must be ink, got {other:?}"),
        }
        *SESSION.lock().unwrap() = None;
    }

    #[test]
    fn send_it_fires_only_as_command() {
        let _g = TEST_LOCK.lock().unwrap();
        fresh(Some("mom"));
        handle_turn("see you soon");
        match handle_turn("ok send it") {
            TurnOutcome::SendReady { contact, message } => {
                assert_eq!(contact, "mom");
                assert!(message.contains("See you soon"));
            }
            other => panic!("expected SendReady, got {other:?}"),
        }
        *SESSION.lock().unwrap() = None;
    }

    #[test]
    fn send_without_draft_or_contact_asks() {
        let _g = TEST_LOCK.lock().unwrap();
        fresh(None);
        // Empty page → asked to dictate, not to send.
        match handle_turn("send it") {
            TurnOutcome::Replied(r) => assert!(r.contains("Nothing written yet")),
            other => panic!("expected dictate prompt, got {other:?}"),
        }
        // Ink but no contact → asked who it's for.
        handle_turn("hello there");
        match handle_turn("send it") {
            TurnOutcome::Replied(r) => assert!(r.contains("Who should")),
            other => panic!("expected ask-who, got {other:?}"),
        }
    }

    #[test]
    fn scratch_and_change_and_exit() {
        let _g = TEST_LOCK.lock().unwrap();
        fresh(Some("mom"));
        handle_turn("I miss you. Take care.");
        match handle_turn("scratch that") {
            TurnOutcome::Dictated(d) => assert!(!d.contains("Take care")),
            other => panic!("expected Dictated, got {other:?}"),
        }
        match handle_turn("change miss to love") {
            TurnOutcome::Dictated(d) => assert!(d.contains("love")),
            other => panic!("expected Dictated, got {other:?}"),
        }
        match handle_turn("discard") {
            TurnOutcome::Exited(_) => {}
            other => panic!("expected Exited, got {other:?}"),
        }
        assert!(!is_active());
    }

    #[test]
    fn resume_keeps_draft() {
        let _g = TEST_LOCK.lock().unwrap();
        fresh(Some("mom"));
        handle_turn("hello there");
        enter(Some("dad".to_string()));
        match card_state() {
            Some((c, d)) => {
                assert_eq!(c.as_deref(), Some("dad"));
                assert!(d.contains("Hello there"));
            }
            None => panic!("expected session"),
        }
        *SESSION.lock().unwrap() = None;
    }

    #[test]
    fn done_closes_the_room_and_keeps_the_page_as_it_is() {
        let _g = TEST_LOCK.lock().unwrap();
        exit();
        fresh(Some("mom"));
        handle_turn("I miss you.");
        for said in ["Done.", "ok done", "I'm done", "That's it.", "Nexus, all done please"] {
            enter(Some("mom".to_string()));
            assert!(card_state().map_or(false, |(_, d)| d.contains("I miss you")), "draft lost before {said}");
            match handle_turn(said) {
                TurnOutcome::Exited(r) => assert_eq!(r, "Done, sir.", "{said}"),
                other => panic!("{said}: expected Exited, got {other:?}"),
            }
            assert!(!is_active(), "{said}: room closed");
        }
        enter(None);
        let (_, d) = card_state().expect("re-opened");
        assert!(d.contains("I miss you"), "the draft is still there after done: {d}");
        exit();
    }

    #[test]
    fn done_inside_a_sentence_is_ink_not_a_door() {
        let _g = TEST_LOCK.lock().unwrap();
        exit();
        fresh(Some("mom"));
        match handle_turn("I am not done yet") {
            TurnOutcome::Dictated(d) => assert!(d.contains("not done yet")),
            other => panic!("expected ink, got {other:?}"),
        }
        exit();
    }

    #[test]
    fn punctuation_does_not_hide_an_exit_door() {
        let _g = TEST_LOCK.lock().unwrap();
        exit();
        fresh(Some("mom"));
        match handle_turn("Discard.") {
            TurnOutcome::Exited(_) => {}
            other => panic!("expected Exited, got {other:?}"),
        }
        assert!(!is_active());
        exit();
    }

    #[test]
    fn silence_finishes_the_room_once_and_keeps_the_draft() {
        let _g = TEST_LOCK.lock().unwrap();
        exit();
        fresh(Some("mom"));
        handle_turn("see you soon");
        assert!(!take_idle_finish(), "a fresh session is not idle");
        SESSION.lock().unwrap().as_mut().unwrap().last_active =
            Instant::now().checked_sub(SESSION_IDLE_TIMEOUT + Duration::from_secs(1)).unwrap();
        assert!(take_idle_finish(), "quiet past the limit finishes it");
        assert!(!take_idle_finish(), "and only once");
        assert!(!is_active());
        enter(None);
        assert!(card_state().unwrap().1.contains("See you soon"), "draft kept");
        exit();
    }
}
