//! Which held alerts have their audio rendered ahead of time, so the line starts the moment the policy lets it speak.
//!
//! A held Medium alert waits at least 30 s for the user to be idle; rendering its audio meanwhile (the cloud voice takes
//! 1-2 s) removes that wait from the moment it is finally spoken. The audio sits in memory only (the text can hold mail
//! subjects), so the set is small and bounded: the oldest is dropped when a new one is admitted. Pure bookkeeping here;
//! `proactive_policy` does the rendering and `tts::forget_line` frees what this module evicts.
use std::collections::VecDeque;
use std::sync::Mutex;

/// At most this many alerts hold rendered audio at once (a few MB each).
pub const MAX_KEPT: usize = 3;
/// Longer lines are not worth rendering ahead (and cost more memory).
pub const MAX_LINE_CHARS: usize = 400;

#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    /// Not worth it (too long, empty, or already kept).
    Skip,
    /// Render it; free `evict` (its text) first if present.
    Keep { evict: Option<String> },
}

#[derive(Default)]
pub struct Kept {
    entries: VecDeque<(String, String)>, // (alert id, text)
}

impl Kept {
    pub fn admit(&mut self, id: &str, text: &str) -> Admission {
        if text.trim().is_empty() || text.chars().count() > MAX_LINE_CHARS || self.entries.iter().any(|(i, _)| i == id) {
            return Admission::Skip;
        }
        let evict = if self.entries.len() >= MAX_KEPT { self.entries.pop_front().map(|(_, t)| t) } else { None };
        self.entries.push_back((id.to_string(), text.to_string()));
        Admission::Keep { evict }
    }

    /// The alert was spoken, shown as a card or dropped: forget it and return its text so the audio can be freed.
    pub fn release(&mut self, id: &str) -> Option<String> {
        let pos = self.entries.iter().position(|(i, _)| i == id)?;
        self.entries.remove(pos).map(|(_, t)| t)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

pub fn admit(id: &str, text: &str) -> Admission {
    KEPT.lock().map(|mut g| g.get_or_insert_with(Kept::default).admit(id, text)).unwrap_or(Admission::Skip)
}

pub fn release(id: &str) -> Option<String> {
    KEPT.lock().ok().and_then(|mut g| g.as_mut().and_then(|k| k.release(id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_most_three_alerts_hold_audio_and_the_oldest_is_evicted() {
        let mut k = Kept::default();
        for n in 1..=3 {
            assert_eq!(k.admit(&format!("a{n}"), &format!("line {n}")), Admission::Keep { evict: None });
        }
        assert_eq!(k.admit("a4", "line 4"), Admission::Keep { evict: Some("line 1".into()) });
        assert_eq!(k.len(), MAX_KEPT);
        assert_eq!(k.admit("a5", "line 5"), Admission::Keep { evict: Some("line 2".into()) });
        assert_eq!(k.len(), MAX_KEPT, "memory use never grows past the bound");
    }

    #[test]
    fn a_duplicate_empty_or_long_line_is_skipped() {
        let mut k = Kept::default();
        assert!(matches!(k.admit("a", "hello"), Admission::Keep { .. }));
        assert_eq!(k.admit("a", "hello again"), Admission::Skip);
        assert_eq!(k.admit("b", "   "), Admission::Skip);
        assert_eq!(k.admit("c", &"x".repeat(MAX_LINE_CHARS + 1)), Admission::Skip);
        assert!(matches!(k.admit("d", &"x".repeat(MAX_LINE_CHARS)), Admission::Keep { .. }));
    }

    #[test]
    fn releasing_returns_the_text_to_free_once() {
        let mut k = Kept::default();
        k.admit("a", "line a");
        assert_eq!(k.release("a"), Some("line a".into()));
        assert_eq!(k.release("a"), None);
        assert_eq!(k.release("never"), None);
        assert_eq!(k.len(), 0);
    }
}
