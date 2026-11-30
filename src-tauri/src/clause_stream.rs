//! Streaming a model's answer into speech (docs/features/195 phase C1): the pure parts.
//!
//! - [`SseBuffer`]: turns raw HTTP body chunks of a server-sent-event stream into `data:` payloads.
//! - [`openai_delta`] / [`gemini_delta`]: the text piece inside one payload (Groq/Cerebras use the
//!   OpenAI chat format; Gemini `streamGenerateContent?alt=sse` its own). Reasoning fields are ignored.
//! - [`ClauseSplitter`]: collects text pieces and hands out speakable clauses. The FIRST clause is cut early
//!   (at a comma once it is long enough) because it decides how soon NEXUS makes a sound; later clauses are
//!   whole sentences so the voice does not sound chopped.
//!
//! No network, no settings, no globals.

/// Collects bytes of an SSE body and yields complete `data:` payloads (without the prefix). Lines may be split
/// across chunks at any byte; `[DONE]` is returned like any other payload.
#[derive(Default)]
pub struct SseBuffer {
    pending: String,
}

impl SseBuffer {
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.pending.find('\n') {
            let line: String = self.pending.drain(..=pos).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if let Some(data) = line.strip_prefix("data:") {
                let data = data.trim_start();
                if !data.is_empty() {
                    out.push(data.to_string());
                }
            }
        }
        out
    }
}

/// The content piece of one OpenAI-compatible stream payload. `None` for `[DONE]`, keep-alives, role-only
/// deltas and reasoning-only deltas (gpt-oss sends `delta.reasoning` separately from `delta.content`).
pub fn openai_delta(payload: &str) -> Option<String> {
    if payload == "[DONE]" {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    let text = v["choices"][0]["delta"]["content"].as_str()?;
    (!text.is_empty()).then(|| text.to_string())
}

/// The text piece of one Gemini stream payload (all text parts of the first candidate, thoughts skipped).
pub fn gemini_delta(payload: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    let parts = v["candidates"][0]["content"]["parts"].as_array()?;
    let text: String = parts
        .iter()
        .filter(|p| !p["thought"].as_bool().unwrap_or(false))
        .filter_map(|p| p["text"].as_str())
        .collect();
    (!text.is_empty()).then_some(text)
}

/// The first clause may end at a comma / colon / semicolon / dash once it has at least this many characters.
pub const FIRST_CLAUSE_MIN_CHARS: usize = 28;
/// A later clause without a sentence end is cut at a comma after this many characters (very long sentences).
pub const LONG_CLAUSE_CHARS: usize = 180;

/// Abbreviations whose trailing period is not a sentence end.
const ABBREVIATIONS: &[&str] = &["mr", "mrs", "ms", "dr", "st", "vs", "etc", "e.g", "i.e", "no", "approx", "jr", "sr"];

#[derive(Default)]
pub struct ClauseSplitter {
    buf: String,
    emitted: usize,
}

impl ClauseSplitter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a piece of model text; returns every clause that is now complete.
    pub fn push(&mut self, piece: &str) -> Vec<String> {
        self.buf.push_str(piece);
        let mut out = Vec::new();
        while let Some(end) = self.next_cut() {
            let clause: String = self.buf.drain(..end).collect();
            if let Some(c) = clean(&clause) {
                out.push(c);
                self.emitted += 1;
            }
        }
        out
    }

    /// The stream ended: whatever is left is the last clause.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        let c = clean(&rest)?;
        self.emitted += 1;
        Some(c)
    }

    /// Byte index just past the next cut point, if the buffer holds a complete clause. A cut needs the
    /// character AFTER the punctuation (whitespace) so "3.5" or "e.g." mid-stream are not cut.
    fn next_cut(&self) -> Option<usize> {
        let b = &self.buf;
        let first = self.emitted == 0;
        let chars: Vec<(usize, char)> = b.char_indices().collect();
        for (k, &(i, c)) in chars.iter().enumerate() {
            // A line break ends a clause (list items, paragraphs) whatever follows it.
            if c == '\n' && b[..i].trim().chars().count() >= 2 {
                return Some(i + 1);
            }
            let Some(&(next_i, next)) = chars.get(k + 1) else { break };
            if !next.is_whitespace() {
                continue;
            }
            let before = &b[..i];
            let len = before.trim().chars().count();
            match c {
                '.' | '!' | '?' => {
                    if c == '.' && is_abbreviation(before) {
                        continue;
                    }
                    if len >= 2 {
                        return Some(next_i);
                    }
                }
                ',' | ';' | ':' => {
                    if len >= LONG_CLAUSE_CHARS {
                        return Some(next_i);
                    }
                    if first && len >= FIRST_CLAUSE_MIN_CHARS {
                        // A colon or semicolon introduces what follows. A comma is only a clause end when the
                        // next word starts a new clause; otherwise it is probably inside a list ("plants,
                        // algae, and bacteria"), and each piece is voiced on its own, so a cut there would
                        // drop the pitch as if the sentence had ended. Live check 2026-11-25, change 202.
                        if c != ',' {
                            return Some(next_i);
                        }
                        match next_word(&b[next_i..]) {
                            Some(w) if starts_clause(&w, before) => return Some(next_i),
                            _ => {} // not a clause word, or the word is not complete yet: keep looking
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }
}

/// The next complete word of `rest` (lowercase), or `None` if it may still be growing (the buffer ends in it).
fn next_word(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    let end = rest.find(|c: char| !c.is_alphabetic() && c != '\'' && c != '\u{2019}')?;
    (end > 0).then(|| rest[..end].to_lowercase())
}

/// Words that open a new clause after a comma ("…, which", "…, though", "…, making").
const CLAUSE_WORDS: &[&str] = &[
    "which", "who", "whose", "where", "when", "while", "whereas", "though", "although", "but", "yet", "so", "then",
    "because", "since", "unless", "until", "if", "as", "meaning", "thus", "hence", "otherwise", "instead",
    "however", "plus",
];

/// Does `word` start a new clause after the comma that ends `before`? A word ending in "-ing" counts
/// ("making", "causing") unless the item before the comma is also an "-ing" word (a list of activities).
fn starts_clause(word: &str, before: &str) -> bool {
    if CLAUSE_WORDS.contains(&word) {
        return true;
    }
    let prev = before
        .rsplit(|c: char| !c.is_alphabetic())
        .find(|w| !w.is_empty())
        .unwrap_or("")
        .to_lowercase();
    word.len() > 4 && word.ends_with("ing") && !prev.ends_with("ing")
}

fn is_abbreviation(before: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    ABBREVIATIONS.contains(&word.as_str()) || (word.len() == 1 && word.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Remove markdown the voice would read out (`**`, `#`, list bullets, backticks) and trim. `None` when
/// nothing speakable is left.
pub fn clean(text: &str) -> Option<String> {
    let mut s = String::with_capacity(text.len());
    for line in text.lines() {
        let l = line.trim_start();
        let l = l.trim_start_matches('#').trim_start();
        let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).unwrap_or(l);
        if !s.is_empty() && !l.is_empty() {
            s.push(' ');
        }
        s.push_str(l);
    }
    let s = s.replace('*', "").replace('`', "").replace("__", "");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.chars().any(|c| c.is_alphanumeric()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split_all(pieces: &[&str]) -> Vec<String> {
        let mut s = ClauseSplitter::new();
        let mut out: Vec<String> = pieces.iter().flat_map(|p| s.push(p)).collect();
        out.extend(s.finish());
        out
    }

    #[test]
    fn sse_lines_split_across_chunks_come_out_whole() {
        let mut b = SseBuffer::default();
        assert!(b.push("data: {\"a\":").is_empty());
        assert_eq!(b.push("1}\n\ndata: [DONE]\n"), vec!["{\"a\":1}".to_string(), "[DONE]".to_string()]);
        assert!(b.push(": keep-alive\r\n").is_empty());
        assert_eq!(b.push("data:x\r\n"), vec!["x".to_string()]);
    }

    #[test]
    fn openai_delta_takes_content_and_ignores_reasoning_role_and_done() {
        assert_eq!(openai_delta(r#"{"choices":[{"delta":{"content":"Hi"}}]}"#).as_deref(), Some("Hi"));
        assert_eq!(openai_delta(r#"{"choices":[{"delta":{"reasoning":"thinking"}}]}"#), None);
        assert_eq!(openai_delta(r#"{"choices":[{"delta":{"role":"assistant","content":""}}]}"#), None);
        assert_eq!(openai_delta("[DONE]"), None);
        assert_eq!(openai_delta("not json"), None);
    }

    #[test]
    fn gemini_delta_joins_text_parts_and_skips_thoughts() {
        let p = r#"{"candidates":[{"content":{"parts":[{"text":"x","thought":true},{"text":"Paris "},{"text":"is"}]}}]}"#;
        assert_eq!(gemini_delta(p).as_deref(), Some("Paris is"));
        assert_eq!(gemini_delta(r#"{"usageMetadata":{}}"#), None);
    }

    #[test]
    fn sentences_are_cut_only_once_the_next_character_is_known() {
        let mut s = ClauseSplitter::new();
        assert!(s.push("Paris is the capital.").is_empty(), "the period might be part of 'capital.com'");
        assert_eq!(s.push(" It has"), vec!["Paris is the capital.".to_string()]);
        assert_eq!(s.finish().as_deref(), Some("It has"));
    }

    #[test]
    fn the_first_clause_is_cut_early_at_a_comma_later_ones_wait_for_the_sentence() {
        let out = split_all(&[
            "The weather today is mostly sunny, though ",
            "a light breeze comes later, so a jacket is fine. Tomorrow rains.",
        ]);
        assert_eq!(
            out,
            vec![
                "The weather today is mostly sunny,".to_string(),
                "though a light breeze comes later, so a jacket is fine.".to_string(),
                "Tomorrow rains.".to_string(),
            ]
        );
    }

    #[test]
    fn the_early_cut_waits_until_the_word_after_the_comma_is_complete() {
        let mut s = ClauseSplitter::new();
        assert!(s.push("The weather today is mostly sunny, whi").is_empty(), "'whi' may still become 'whi…'");
        assert_eq!(s.push("ch is nice"), vec!["The weather today is mostly sunny,".to_string()]);
    }

    /// Real answers from the live run of 2026-11-25 (docs/testing/runs/stream-answers-live-20261125.json):
    /// a comma inside a list must not end the first clause; a comma before a new clause should.
    #[test]
    fn real_answers_are_not_cut_inside_lists() {
        let first = |text: &str| split_all(&[text]).into_iter().next().unwrap();
        // Lists: no cut at the list comma (the bad cut the live run made is named).
        for (text, bad) in [
            (
                "Photosynthesis is the process plants, algae, and some bacteria use to convert sunlight into glucose. It powers life.",
                "plants,",
            ),
            ("Weather describes the day-to-day conditions like temperature, rain or wind, while climate is the average.", "temperature,"),
            ("A vaccine introduces a harmless piece of a pathogen like a protein, inactivated virus, or mRNA. It trains you.", "protein,"),
            ("Immerse yourself daily: combine short, focused study sessions with listening to native media.", "short,"),
        ] {
            let f = first(text);
            assert!(!f.ends_with(bad), "cut inside a list: {f:?}");
        }
        // ...and the comma that does start a new clause is still used.
        assert_eq!(
            first("Weather describes the day-to-day conditions like temperature, rain or wind, while climate is the average."),
            "Weather describes the day-to-day conditions like temperature, rain or wind,"
        );
        // New clauses: the early cut still happens.
        assert_eq!(
            first("Cats purr by rapidly contracting the muscles in their larynx, which creates a vibration."),
            "Cats purr by rapidly contracting the muscles in their larynx,"
        );
        assert_eq!(
            first("Compound interest is the interest you earn on both your principal and past interest, causing growth."),
            "Compound interest is the interest you earn on both your principal and past interest,"
        );
        assert_eq!(
            first("Octopuses have three hearts and two of them pump blood to the gills, while the third serves the body."),
            "Octopuses have three hearts and two of them pump blood to the gills,"
        );
        // A list of "-ing" activities is not a new clause.
        assert!(first("Good hobbies for relaxing include running, swimming, and cycling in the park.").ends_with('.'));
        // "Immerse yourself daily:" is too short for an early cut, so the first sentence goes whole.
        assert_eq!(first("Try a consistent wind-down routine: dim the lights."), "Try a consistent wind-down routine:");
    }

    #[test]
    fn a_short_opening_comma_is_not_a_clause() {
        assert_eq!(split_all(&["Yes, it is. "]), vec!["Yes, it is.".to_string()]);
    }

    #[test]
    fn decimals_abbreviations_and_initials_do_not_cut() {
        let out = split_all(&["It costs 3.5 dollars, says Dr. Rao of the U. S. office. Done."]);
        assert_eq!(out, vec!["It costs 3.5 dollars, says Dr. Rao of the U. S. office.".to_string(), "Done.".to_string()]);
    }

    #[test]
    fn markdown_is_not_read_aloud() {
        let out = split_all(&["## Steps\n", "- **Open** the `settings` page.\n", "- Click save\n- Done"]);
        assert_eq!(
            out,
            vec![
                "Steps".to_string(),
                "Open the settings page.".to_string(),
                "Click save".to_string(),
                "Done".to_string(),
            ]
        );
    }

    #[test]
    fn a_very_long_sentence_is_cut_at_a_comma() {
        let long = "word ".repeat(40);
        let mut s = ClauseSplitter::new();
        s.emitted = 1; // not the first clause
        let out = s.push(&format!("{long}, more text"));
        assert_eq!(out.len(), 1);
        assert!(out[0].ends_with(','));
    }

    #[test]
    fn nothing_speakable_gives_nothing() {
        assert_eq!(clean("  **  \n - "), None);
        assert_eq!(clean("Jane Austen wrote *Pride and Prejudice*.").as_deref(), Some("Jane Austen wrote Pride and Prejudice."));
        assert!(split_all(&["", "   "]).is_empty());
    }
}
