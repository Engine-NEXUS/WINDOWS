//! Dictation text cleanup: raw speech-to-text in, text worth typing out.
//!
//! Pure, no I/O, no clocks. Everything the user says while dictating goes through [`clean`] before it
//! is typed. Rules are deliberately conservative: when in doubt the words are kept as spoken, because
//! silently rewriting what someone dictated is worse than leaving a filler word in.
//!
//! What it does: keeps everything STT wrote (punctuation, quotes, brackets, dashes, emoji, the marks of Indian
//! scripts), drops um/uh fillers, turns spoken punctuation and layout words ("comma", "question mark", "new line",
//! "new paragraph", quotes, brackets) into the real characters unless the speaker is talking about them ("a full
//! stop", "a new line of products"), applies "scratch that" (alone = undo the previous insertion, as do "delete
//! that" and "strike that"; between two pauses = drop what came before it) and a "no, wait" correction said with its
//! pauses,
//! capitalises sentences and the pronoun "I", turns spoken numbers before units into digits
//! ("five dollars" -> "5 dollars"), writes clock times with am or pm as "9:00 am" / "9:30 pm", strips the trailing period for one-line targets, and applies a user
//! dictionary.

/// Where the text is going and what came before it.
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    /// Nothing typed yet in this dictation, or the previous insertion ended a sentence / line.
    pub at_sentence_start: bool,
    /// One-line target (chat box, search field, address bar): no sentence-final period, no line breaks.
    pub single_line: bool,
    /// User dictionary: (spoken, written), matched as whole words, case-insensitive.
    pub dictionary: Vec<(String, String)>,
}

/// Result of cleaning one utterance.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cleaned {
    /// Text to insert (may contain `\n`). Empty when the utterance was only a command.
    pub text: String,
    /// "scratch that" with nothing else: remove the previous insertion.
    pub scratch_previous: bool,
}

const FILLERS: &[&str] = &["um", "umm", "uh", "uhh", "uhm", "er", "erm", "hmm", "mm", "mmm"];
const PUNCT_CHARS: &[char] = &[',', '.', '?', '!', ':', ';'];

/// STT punctuation is carried through as its own one-character "word".
fn is_marker(w: &str) -> bool {
    w.len() == 1 && w.chars().next().map_or(false, |c| PUNCT_CHARS.contains(&c))
}

/// Words as speech-to-text wrote them: names and acronyms arrive with their capitals (every match below ignores
/// case). Only trailing `, . ? ! : ;` are split off, as marker words. Everything else stays on its word: quotes,
/// brackets, dashes, emoji, the vowel marks of Indian scripts, and an ellipsis.
fn words_of(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tok in raw.split_whitespace() {
        let mut core = tok;
        let mut trailing: Vec<char> = Vec::new();
        while let Some(last) = core.chars().last() {
            if !PUNCT_CHARS.contains(&last) || core.ends_with("..") {
                break;
            }
            trailing.push(last);
            core = &core[..core.len() - last.len_utf8()];
        }
        if !core.is_empty() {
            out.push(core.to_string());
        }
        for c in trailing.into_iter().rev() {
            out.push(c.to_string());
        }
    }
    out
}

/// Words without punctuation markers (for phrase matching).
fn plain(words: &[String]) -> Vec<&str> {
    words.iter().filter(|w| !is_marker(w)).map(|w| w.as_str()).collect()
}

fn is_scratch_phrase(words: &[String]) -> bool {
    matches!(
        plain(words).join(" ").to_lowercase().as_str(),
        "scratch that" | "delete that" | "undo that" | "remove that" | "strike that" | "never mind that"
    )
}

/// One token of the working stream.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    /// Punctuation glued to the previous word.
    Punct(&'static str),
    /// Opening bracket/quote: glued to the NEXT word.
    Open(&'static str),
    /// Closing bracket/quote: glued to the previous word.
    Close(&'static str),
    /// Line break(s).
    Break(&'static str),
    /// New line + "- ".
    Bullet,
}

fn starts_with_phrase(w: &[String], i: usize, phrase: &[&str]) -> bool {
    i + phrase.len() <= w.len() && phrase.iter().enumerate().all(|(k, p)| w[i + k].eq_ignore_ascii_case(p))
}

/// Everything after `from` is punctuation markers (or nothing).
fn only_markers_after(w: &[String], from: usize) -> bool {
    w.iter().skip(from).all(|x| is_marker(x))
}

fn marker_static(w: &str) -> &'static str {
    match w {
        "," => ",",
        "." => ".",
        "?" => "?",
        "!" => "!",
        ":" => ":",
        _ => ";",
    }
}

/// "scratch that" said between two pauses inside an utterance (its start counts as a pause, and so does its end).
/// "Delete that" and "strike that" are too ordinary for this: they work only on their own.
fn scratch_between_pauses(w: &[String], i: usize) -> bool {
    starts_with_phrase(w, i, &["scratch", "that"])
        && (i == 0 || is_marker(&w[i - 1]))
        && w.get(i + 2).map_or(i > 0, |x| is_marker(x))
}

/// A self-correction starting at `i` ("no, wait", "wait, no", "sorry I mean"), said with its pauses: the index after
/// it. A comma must come before it, and "no, wait" needs a pause after it too, so "I said no, wait for me" is words.
fn correction_at(w: &[String], i: usize) -> Option<usize> {
    if i == 0 || w[i - 1] != "," {
        return None;
    }
    let is = |at: usize, word: &str| w.get(at).is_some_and(|x| x.eq_ignore_ascii_case(word));
    let past_pause = |at: usize| if w.get(at).is_some_and(|x| is_marker(x)) { at + 1 } else { at };
    let second_at = past_pause(i + 1);
    for (first, second) in [("no", "wait"), ("wait", "no")] {
        if is(i, first) && is(second_at, second) && w.get(second_at + 1).is_some_and(|x| is_marker(x)) {
            return Some(second_at + 1);
        }
    }
    (is(i, "sorry") && is(second_at, "i") && is(second_at + 1, "mean")).then_some(second_at + 2)
}

/// Is the speaker talking about the mark ("a full stop", "the next line", "a new line of products") instead of asking
/// for it? A closing quote or bracket is never judged this way: the words inside may well end in "the".
fn talked_about(w: &[String], i: usize, used: usize, tok: &Tok) -> bool {
    const ARTICLES: &[&str] = &["a", "an", "the", "my", "your", "his", "her", "our", "their", "its", "every", "each", "another"];
    let back = |n: usize| i.checked_sub(n).map(|at| w[at].to_lowercase());
    let article = |x: Option<String>| x.is_some_and(|x| ARTICLES.contains(&x.as_str()));
    if matches!(tok, Tok::Close(_)) {
        return false;
    }
    // "item a, semicolon, item b": there "a" is a label, not an article
    let label = back(1).as_deref() == Some("a")
        && back(2).is_some_and(|x| matches!(x.as_str(), "item" | "option" | "point" | "plan" | "part" | "section" | "type" | "group"));
    (article(back(1)) && !label)
        || (back(1).is_some_and(|x| matches!(x.as_str(), "big" | "huge")) && article(back(2)))
        // "thanks comma of course" is still a comma, so only layout words are judged by a following "of"
        || (matches!(tok, Tok::Break(_) | Tok::Bullet) && w.get(i + used).is_some_and(|x| x.eq_ignore_ascii_case("of")))
}

/// A hesitation sound. "ER" and "MM" in capitals are names, and "mm" after a number is millimetres.
fn is_filler(w: &[String], i: usize) -> bool {
    let bare = w[i].trim_end_matches(['.', '\u{2026}']);
    let in_capitals = bare.len() > 1 && bare.chars().all(|c| c.is_ascii_uppercase());
    let millimetres = bare.eq_ignore_ascii_case("mm") && i > 0 && w[i - 1].ends_with(|c: char| c.is_ascii_digit());
    FILLERS.contains(&bare.to_lowercase().as_str()) && !in_capitals && !millimetres
}

/// Quotes and brackets that can hug a word.
const HUGGERS: &[char] = &['"', '\'', '(', ')', '[', ']', '{', '}', '\u{201C}', '\u{201D}', '\u{2018}', '\u{2019}'];

/// Spoken punctuation / layout words -> tokens.
fn punctuation_at(w: &[String], i: usize) -> Option<(Tok, usize)> {
    let at = |p: &[&str]| starts_with_phrase(w, i, p);
    let before_break = |len: usize| {
        let j = {
            let mut j = i + len;
            while j < w.len() && is_marker(&w[j]) {
                j += 1;
            }
            j
        };
        j < w.len() && (starts_with_phrase(w, j, &["new", "line"]) || starts_with_phrase(w, j, &["new", "paragraph"]))
    };
    if at(&["comma"]) {
        return Some((Tok::Punct(","), 1));
    }
    if at(&["full", "stop"]) {
        return Some((Tok::Punct("."), 2));
    }
    // "period"/"colon" are also ordinary nouns ("a period of time"): punctuation only at the end of
    // the utterance or right before a line break.
    if at(&["period"]) && (only_markers_after(w, i + 1) || before_break(1)) {
        return Some((Tok::Punct("."), 1));
    }
    if at(&["colon"]) && (only_markers_after(w, i + 1) || before_break(1)) {
        return Some((Tok::Punct(":"), 1));
    }
    if at(&["question", "mark"]) {
        return Some((Tok::Punct("?"), 2));
    }
    if at(&["exclamation", "mark"]) || at(&["exclamation", "point"]) {
        return Some((Tok::Punct("!"), 2));
    }
    if at(&["semicolon"]) {
        return Some((Tok::Punct(";"), 1));
    }
    if at(&["semi", "colon"]) {
        return Some((Tok::Punct(";"), 2));
    }
    if at(&["new", "paragraph"]) {
        return Some((Tok::Break("\n\n"), 2));
    }
    if at(&["new", "line"]) || at(&["next", "line"]) {
        return Some((Tok::Break("\n"), 2));
    }
    if at(&["bullet", "point"]) {
        return Some((Tok::Bullet, 2));
    }
    if at(&["open", "quote"]) || at(&["begin", "quote"]) {
        return Some((Tok::Open("\""), 2));
    }
    if at(&["close", "quote"]) || at(&["end", "quote"]) {
        return Some((Tok::Close("\""), 2));
    }
    if at(&["unquote"]) {
        return Some((Tok::Close("\""), 1));
    }
    if at(&["open", "bracket"]) || at(&["open", "parenthesis"]) || at(&["open", "paren"]) {
        return Some((Tok::Open("("), 2));
    }
    if at(&["close", "bracket"]) || at(&["close", "parenthesis"]) || at(&["close", "paren"]) {
        return Some((Tok::Close(")"), 2));
    }
    None
}

// ── numbers ────────────────────────────────────────────────────────────────────────────────

fn small_number(word: &str) -> Option<u32> {
    Some(match word {
        "zero" => 0,
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        _ => return None,
    })
}

fn tens(word: &str) -> Option<u32> {
    Some(match word {
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

/// 0..=99 starting at `i`: (value, words used).
fn number_at(w: &[String], i: usize) -> Option<(u32, usize)> {
    let first = w.get(i)?.to_lowercase();
    if let Some(t) = tens(&first) {
        if let Some(n) = w.get(i + 1).and_then(|x| small_number(&x.to_lowercase())).filter(|n| (1..=9).contains(n)) {
            return Some((t + n, 2));
        }
        return Some((t, 1));
    }
    small_number(&first).map(|n| (n, 1))
}

/// Unit words that make a number a quantity worth writing as digits: (written unit, words used).
fn unit_after(w: &[String], i: usize) -> Option<(String, usize)> {
    let lower = w.get(i)?.to_lowercase();
    let a = lower.as_str();
    match a {
        "percent" => Some(("%".to_string(), 1)),
        "pm" | "am" => Some((a.to_string(), 1)),
        "p" | "a" if w.get(i + 1).is_some_and(|x| x.eq_ignore_ascii_case("m")) => Some((format!("{a}m"), 2)),
        "dollars" | "dollar" => Some(("dollars".to_string(), 1)),
        "rupees" | "rupee" => Some(("rupees".to_string(), 1)),
        "o'clock" => Some(("o'clock".to_string(), 1)),
        "mm" => Some(("mm".to_string(), 1)),
        _ => None,
    }
}

// ── clock times ─────────────────────────────────────────────────────────────────────────────

/// A spoken or written am/pm at `i`: ("am" or "pm", words used, written with dots).
fn meridiem_at(w: &[String], i: usize) -> Option<(&'static str, usize, bool)> {
    let word = w.get(i)?.to_lowercase();
    let next_is_m = w.get(i + 1).is_some_and(|x| x.eq_ignore_ascii_case("m"));
    match word.as_str() {
        "am" => Some(("am", 1, false)),
        "pm" => Some(("pm", 1, false)),
        "a.m" => Some(("am", 1, true)),
        "p.m" => Some(("pm", 1, true)),
        "a" if next_is_m => Some(("am", 2, false)),
        "p" if next_is_m => Some(("pm", 2, false)),
        _ => None,
    }
}

/// "9", "9.30", "9:30", "9-30" or "930": (hour, minutes if they are part of the number). "500" is left alone, as
/// "500 pm" can mean "500 per month".
fn clock_digits(s: &str) -> Option<(u32, Option<u32>)> {
    let number = |d: &str| (!d.is_empty() && d.chars().all(|c| c.is_ascii_digit())).then(|| d.parse::<u32>().ok()).flatten();
    if let Some((h, m)) = s.split_once(['.', ':', '-']) {
        return if h.len() <= 2 && m.len() == 2 { Some((number(h)?, Some(number(m)?))) } else { None };
    }
    let value = number(s)?;
    match s.len() {
        1 | 2 => Some((value, None)),
        3 | 4 if value % 100 != 0 => Some((value / 100, Some(value % 100))),
        _ => None,
    }
}

/// Minutes said as their own words after the hour: "30", "05", "thirty", "forty five", "oh five".
fn minutes_at(w: &[String], i: usize) -> Option<(u32, usize)> {
    let first = w.get(i)?.to_lowercase();
    if first.len() == 2 && first.chars().all(|c| c.is_ascii_digit()) {
        return first.parse().ok().map(|m| (m, 1));
    }
    if first == "oh" || first == "o" {
        let digit = small_number(&w.get(i + 1)?.to_lowercase()).filter(|n| (1..=9).contains(n))?;
        return Some((digit, 2));
    }
    number_at(w, i).filter(|(m, _)| *m >= 10)
}

/// A clock time with am or pm starting at `i`, written "9:30 pm": (text, words used, am/pm was written with dots).
fn time_at(w: &[String], i: usize) -> Option<(String, usize, bool)> {
    let first = w.get(i)?.to_lowercase();
    // am/pm stuck to the digits: "9pm", "9.30p.m"
    let stuck = [("a.m", "am"), ("p.m", "pm"), ("am", "am"), ("pm", "pm")].iter().find_map(|(end, half)| {
        let (hour, minutes) = clock_digits(first.strip_suffix(end)?)?;
        Some((hour, minutes, *half, end.contains('.')))
    });
    let (hour, minutes, half, used, dotted) = match stuck {
        Some((hour, minutes, half, dotted)) => (hour, minutes, half, 1, dotted),
        None => {
            let (hour, mut minutes) = match clock_digits(&first) {
                Some(read) => read,
                None => (small_number(&first)?, None),
            };
            let mut used = 1;
            if minutes.is_none() {
                if let Some((m, n)) = minutes_at(w, i + 1).filter(|(_, n)| meridiem_at(w, i + 1 + n).is_some()) {
                    minutes = Some(m);
                    used += n;
                }
            }
            let (half, n, dotted) = meridiem_at(w, i + used)?;
            (hour, minutes, half, used + n, dotted)
        }
    };
    if !(1..=12).contains(&hour) || minutes.is_some_and(|m| m > 59) {
        return None;
    }
    let back = |n: usize| i.checked_sub(n).map(|at| w[at].to_lowercase());
    let before = back(1);
    // "half past nine pm" and "quarter to 9 pm" are not "9:00 pm"
    let counted_from = before.as_deref() == Some("past")
        || (before.as_deref() == Some("to")
            && back(2).is_some_and(|x| matches!(x.as_str(), "quarter" | "minute" | "minutes" | "twenty")));
    // "number 9 am I right" is a question, not a time
    let question = half == "am"
        && minutes.is_none()
        && w.get(i + used).is_some_and(|x| x.eq_ignore_ascii_case("i"))
        && before.as_deref().is_some_and(|x| !matches!(x, "at" | "by" | "from" | "until" | "till" | "around" | "after" | "before" | "to"));
    if counted_from || question || before.as_deref().is_some_and(|x| tens(x).is_some()) {
        return None;
    }
    Some((format!("{hour}:{:02} {half}", minutes.unwrap_or(0)), used, dotted))
}

// ── the cleaner ─────────────────────────────────────────────────────────────────────────────

pub fn clean(raw: &str, ctx: &Ctx) -> Cleaned {
    let raw = raw.trim();
    if raw.is_empty() {
        return Cleaned::default();
    }

    let mut words = words_of(raw);
    // "Nexus, scratch that." — a leading address is not dictation.
    while words.first().map_or(false, |w| w.eq_ignore_ascii_case("nexus")) && plain(&words).len() > 1 {
        words.remove(0);
        while words.first().map_or(false, |w| is_marker(w)) {
            words.remove(0);
        }
    }
    // marks and brackets on their own are noise; emoji and other scripts are not
    if !plain(&words).iter().any(|w| w.chars().any(|c| c.is_alphanumeric() || !c.is_ascii())) {
        return Cleaned::default();
    }
    if is_scratch_phrase(&words) {
        return Cleaned { text: String::new(), scratch_previous: true };
    }

    // 1. Mid-utterance backtracking: keep only what follows the LAST "scratch that" said between pauses.
    let start = (0..words.len()).rev().find(|&i| scratch_between_pauses(&words, i)).map_or(0, |i| i + 2);
    let mut words: Vec<String> = words[start..].to_vec();
    while words.first().map_or(false, |w| is_marker(w)) {
        words.remove(0);
    }
    if plain(&words).is_empty() {
        return Cleaned::default();
    }

    // 2. Paused correction: drop the clause before the marker (back to the previous comma/period).
    let mut i = 0;
    while i < words.len() {
        let Some(mut tail_from) = correction_at(&words, i) else {
            i += 1;
            continue;
        };
        let mut from = i;
        // skip the pause marker directly before the marker words ("bob, no wait")
        while from > 0 && is_marker(&words[from - 1]) {
            from -= 1;
        }
        // walk back over the clause being corrected, stopping at an earlier boundary
        while from > 0 && !is_marker(&words[from - 1]) && !words[from - 1].eq_ignore_ascii_case("comma") {
            from -= 1;
        }
        while tail_from < words.len() && is_marker(&words[tail_from]) {
            tail_from += 1;
        }
        let head: Vec<String> = words[..from].to_vec();
        let tail: Vec<String> = words[tail_from..].to_vec();
        words = [head, tail].concat();
        i = from;
    }
    if plain(&words).is_empty() {
        return Cleaned::default();
    }

    // 3. Words -> tokens (markers, fillers, spoken punctuation, numbers, dictionary).
    let mut toks: Vec<Tok> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if is_marker(&words[i]) {
            toks.push(Tok::Punct(marker_static(&words[i])));
            i += 1;
            continue;
        }
        let asked_for = punctuation_at(&words, i).filter(|(tok, used)| !talked_about(&words, i, *used, tok));
        if let Some((tok, used)) = asked_for {
            toks.push(tok);
            i += used;
            continue;
        }
        let w = words[i].as_str();
        if is_filler(&words, i) {
            i += 1;
            continue;
        }
        if let Some((time, used, dotted)) = time_at(&words, i) {
            toks.push(Tok::Word(time));
            i += used;
            // the last dot of "p.m." belongs to the abbreviation unless it also ends the sentence
            if dotted
                && words.get(i).is_some_and(|x| x == ".")
                && words.get(i + 1).is_some_and(|x| is_marker(x) || x.starts_with(char::is_lowercase))
            {
                i += 1;
            }
            continue;
        }
        if let Some((n, used)) = number_at(&words, i) {
            if let Some((unit, uused)) = unit_after(&words, i + used) {
                if unit == "%" {
                    toks.push(Tok::Word(format!("{n}%")));
                } else {
                    toks.push(Tok::Word(n.to_string()));
                    // "one dollar" is written "1 dollar", never "1 dollars".
                    let unit = match (n, unit.as_str()) {
                        (1, "dollars") => "dollar".to_string(),
                        (1, "rupees") => "rupee".to_string(),
                        _ => unit,
                    };
                    toks.push(Tok::Word(unit));
                }
                i += used + uused;
                continue;
            }
        }
        let core = w.trim_matches(HUGGERS);
        let written = ctx
            .dictionary
            .iter()
            .find(|(spoken, _)| !core.is_empty() && spoken.eq_ignore_ascii_case(core))
            .map(|(_, written)| w.replacen(core, written, 1))
            .unwrap_or_else(|| w.to_string());
        toks.push(Tok::Word(written));
        i += 1;
    }

    // 4. Tokens -> text.
    let mut out = String::new();
    let mut glue_next = false; // after an opening bracket/quote or a line break: no space
    let mut capitalise = ctx.at_sentence_start;
    for t in &toks {
        match t {
            Tok::Word(word) => {
                if !out.is_empty() && !glue_next {
                    out.push(' ');
                }
                glue_next = false;
                let continuing = out.is_empty() && !ctx.at_sentence_start && !ctx.single_line;
                let word = if continuing { without_opening_capital(word) } else { word.clone() };
                out.push_str(&finish_word(&word, capitalise));
                // a dash or an emoji at the start does not use up the capital of the first word
                capitalise &= !word.chars().any(char::is_alphanumeric);
            }
            Tok::Punct(p) => {
                // hugs the previous word; a stray one at the start or after other punctuation is dropped
                let last = out.chars().last();
                if last.map_or(false, |c| !c.is_whitespace() && !PUNCT_CHARS.contains(&c) && c != '(') {
                    out.push_str(p);
                    if matches!(*p, "." | "?" | "!") {
                        capitalise = true;
                    }
                } else if last.map_or(false, |c| matches!(c, ',' | ':' | ';')) && matches!(*p, "." | "?" | "!") {
                    // "comma" then STT's own "." : the stronger mark wins
                    out.pop();
                    out.push_str(p);
                    capitalise = true;
                }
            }
            Tok::Open(o) => {
                if !out.is_empty() && !glue_next && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push_str(o);
                glue_next = true;
            }
            Tok::Close(c) => {
                out.push_str(c);
                glue_next = false;
            }
            Tok::Break(b) => {
                if ctx.single_line {
                    continue; // a one-line field cannot take a line break
                }
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push_str(b);
                glue_next = true;
                capitalise = true;
            }
            Tok::Bullet => {
                if ctx.single_line {
                    continue;
                }
                while out.ends_with(' ') {
                    out.pop();
                }
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("- ");
                glue_next = true;
            }
        }
    }

    // 5. One-line targets: STT's own trailing period is noise ("search for cats." -> "search for cats").
    if ctx.single_line {
        let t = out.trim_end();
        if t.ends_with('.') && !t.ends_with("..") {
            out = t[..t.len() - 1].to_string();
        }
    }
    Cleaned { text: out, scratch_previous: false }
}

/// Speech-to-text starts every recording with a capital. When the text continues a sentence, an ordinary word loses
/// it; anything else ("John", "GitHub", "NASA") keeps its own.
fn without_opening_capital(word: &str) -> String {
    const ORDINARY: &[&str] = &[
        "a", "an", "and", "also", "are", "as", "at", "be", "because", "but", "by", "can", "could", "for", "from", "he",
        "if", "in", "is", "it", "it's", "its", "not", "of", "on", "or", "she", "should", "so", "that", "the", "then",
        "these", "they", "this", "those", "to", "was", "we", "were", "when", "which", "while", "with", "would", "you",
    ];
    let mut letters = word.chars();
    let title_case = letters.next().is_some_and(char::is_uppercase) && letters.all(|c| !c.is_uppercase());
    if title_case && ORDINARY.contains(&word.to_lowercase().as_str()) {
        word.to_lowercase()
    } else {
        word.to_string()
    }
}

/// Capitalise (sentence start / pronoun "I") and expand "i'm"-style contractions.
fn finish_word(word: &str, capitalise: bool) -> String {
    let mut w = word.to_string();
    if w == "i" {
        w = "I".to_string();
    } else if let Some(rest) = w.strip_prefix("i'") {
        w = format!("I'{rest}");
    }
    // Weekdays and months are always written with a capital. "may" and "march" are left out: they are ordinary
    // words far more often than months.
    const ALWAYS_CAPITAL: &[&str] = &[
        "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "january", "february", "april",
        "june", "july", "august", "september", "october", "november", "december",
    ];
    let capitalise = capitalise || ALWAYS_CAPITAL.contains(&w.to_lowercase().as_str());
    if capitalise {
        // the first letter, past any opening quote or bracket; "3rd" keeps its small letters
        if let Some((at, first)) = w.char_indices().find(|(_, c)| c.is_alphanumeric()) {
            w.replace_range(at..at + first.len_utf8(), &first.to_uppercase().to_string());
        }
    }
    w
}

/// Does the inserted text end a sentence or line (the next utterance should start capitalised)?
pub fn ends_sentence(inserted: &str) -> bool {
    // the sentence may close inside a quote or bracket: 'He said "go."'
    let t = inserted.trim_end_matches(|c: char| c == ' ' || HUGGERS.contains(&c));
    t.is_empty() || t.ends_with(['.', '?', '!', '\n'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Ctx {
        Ctx { at_sentence_start: true, single_line: false, dictionary: vec![] }
    }
    fn line() -> Ctx {
        Ctx { at_sentence_start: false, single_line: true, dictionary: vec![] }
    }
    fn t(raw: &str) -> String {
        clean(raw, &doc()).text
    }

    #[test]
    fn plain_text_is_capitalised_and_stt_punctuation_is_kept() {
        assert_eq!(t("hello this is a test"), "Hello this is a test");
        assert_eq!(t("Hello, this is a test."), "Hello, this is a test.");
        assert_eq!(t("hello comma this is a test full stop"), "Hello, this is a test.");
        // spoken AND recognised punctuation do not double up
        assert_eq!(t("hello comma, this is a test full stop."), "Hello, this is a test.");
    }

    #[test]
    fn capitals_and_symbols_that_speech_to_text_wrote_are_kept() {
        assert_eq!(t("John met NASA at GitHub in Paris."), "John met NASA at GitHub in Paris.");
        assert_eq!(t("I use C++ and C# on my iPhone"), "I use C++ and C# on my iPhone");
        assert_eq!(t("tag it #urgent and ask @asha"), "Tag it #urgent and ask @asha");
        assert_eq!(clean("Thanks Priya", &line()).text, "Thanks Priya");
    }

    #[test]
    fn spoken_commands_work_whatever_the_capitals() {
        assert!(clean("Scratch That.", &doc()).scratch_previous);
        assert_eq!(t("Dear Sam Comma New Line thanks Full Stop"), "Dear Sam,\nThanks.");
        assert_eq!(t("Um, Meet at Five P M"), "Meet at 5:00 pm");
        assert_eq!(t("Meet Bob, No, Wait, Meet Alice"), "Meet Alice");
        assert_eq!(t("see you monday"), "See you Monday");
    }

    #[test]
    fn a_continuing_sentence_loses_only_an_ordinary_opening_capital() {
        let mid = Ctx { at_sentence_start: false, single_line: false, dictionary: vec![] };
        assert_eq!(clean("And then we left", &mid).text, "and then we left");
        assert_eq!(clean("John then left", &mid).text, "John then left");
        assert_eq!(clean("NASA agreed", &mid).text, "NASA agreed");
        assert_eq!(clean("It's late", &mid).text, "it's late");
        assert_eq!(clean("The end", &line()).text, "The end", "a chat or search box keeps what was said");
    }

    #[test]
    fn fillers_are_dropped_but_real_words_stay() {
        assert_eq!(t("um hello uh world"), "Hello world");
        assert_eq!(t("so er I think we should go"), "So I think we should go");
        assert_eq!(t("the umbrella is here"), "The umbrella is here");
        assert_eq!(t("Um, hello."), "Hello.");
    }

    #[test]
    fn spoken_punctuation_becomes_characters() {
        assert_eq!(t("dear sam comma new line thanks for the update full stop"), "Dear sam,\nThanks for the update.");
        assert_eq!(t("are you coming question mark"), "Are you coming?");
        assert_eq!(t("that is great exclamation mark"), "That is great!");
        assert_eq!(t("note colon"), "Note:");
        assert_eq!(t("first part semicolon second part"), "First part; second part");
    }

    #[test]
    fn period_and_colon_are_only_punctuation_at_the_end() {
        assert_eq!(t("this is a period of time"), "This is a period of time");
        assert_eq!(t("that is all period"), "That is all.");
        assert_eq!(t("the colon is part of the body"), "The colon is part of the body");
    }

    #[test]
    fn layout_words() {
        assert_eq!(t("first line new paragraph second line"), "First line\n\nSecond line");
        assert_eq!(
            t("shopping list new line bullet point milk new line bullet point eggs"),
            "Shopping list\n- Milk\n- Eggs"
        );
        assert_eq!(clean("hello new line world", &line()).text, "hello world");
    }

    #[test]
    fn quotes_and_brackets_hug_their_content() {
        assert_eq!(t("he said open quote hello there close quote"), "He said \"hello there\"");
        assert_eq!(t("see open bracket figure two close bracket"), "See (figure two)");
    }

    #[test]
    fn capitalisation_continues_across_utterances() {
        let mid = Ctx { at_sentence_start: false, single_line: false, dictionary: vec![] };
        assert_eq!(clean("and then we left", &mid).text, "and then we left");
        let after_period = Ctx { at_sentence_start: true, ..mid.clone() };
        assert_eq!(clean("and then we left", &after_period).text, "And then we left");
        assert_eq!(t("i think i'm right and i'll prove it"), "I think I'm right and I'll prove it");
        assert_eq!(t("one thing full stop another thing"), "One thing. Another thing");
    }

    #[test]
    fn scratch_that_alone_undoes_the_previous_insertion() {
        for p in ["scratch that", "Scratch that.", "Nexus, scratch that.", "delete that", "undo that"] {
            let c = clean(p, &doc());
            assert!(c.scratch_previous && c.text.is_empty(), "{p}");
        }
        assert!(!clean("please do not scratch that surface", &doc()).scratch_previous);
    }

    #[test]
    fn scratch_that_inside_an_utterance_drops_what_came_before_it() {
        assert_eq!(t("meet me at five, scratch that, meet me at six"), "Meet me at six");
        assert_eq!(t("hello world. Scratch that."), "");
        // without a pause the words are what was said: losing them would be worse than typing them
        assert_eq!(t("meet me at five scratch that meet me at six"), "Meet me at five scratch that meet me at six");
    }

    #[test]
    fn a_paused_correction_replaces_the_last_clause() {
        assert_eq!(t("send it to bob, no, wait, send it to alice"), "Send it to alice");
        assert_eq!(t("hello comma send it to bob, no wait, alice"), "Hello, alice");
        assert_eq!(t("see you tomorrow, sorry I mean on friday"), "On Friday");
        assert_eq!(t("the meeting is on tuesday in october"), "The meeting is on Tuesday in October");
        assert_eq!(t("you may march with us"), "You may march with us");
    }

    #[test]
    fn an_unpaused_no_wait_is_just_words() {
        assert_eq!(t("i have no wait time today"), "I have no wait time today");
        assert_eq!(t("there is no wait for the bus"), "There is no wait for the bus");
    }

    #[test]
    fn numbers_become_digits_only_before_units() {
        assert_eq!(t("meet at five p m"), "Meet at 5:00 pm");
        assert_eq!(t("it grew twenty five percent"), "It grew 25%");
        assert_eq!(t("about forty dollars"), "About 40 dollars");
        assert_eq!(t("it costs one dollar"), "It costs 1 dollar");
        assert_eq!(t("one dollars"), "1 dollar");
        assert_eq!(t("give him one rupee"), "Give him 1 rupee");
        assert_eq!(t("two rupees"), "2 rupees");
        assert_eq!(t("i have five apples"), "I have five apples");
        assert_eq!(t("call at seven o'clock"), "Call at 7 o'clock");
    }

    #[test]
    fn a_time_with_am_or_pm_is_written_with_a_colon_and_minutes() {
        for (said, typed) in [
            ("meet at 9 am", "Meet at 9:00 am"),
            ("meet at 9 AM.", "Meet at 9:00 am."),
            ("meet at 9am", "Meet at 9:00 am"),
            ("meet at 9 30 pm", "Meet at 9:30 pm"),
            ("meet at 9.30 pm", "Meet at 9:30 pm"),
            ("meet at 9.30 PM.", "Meet at 9:30 pm."),
            ("meet at 9.30pm", "Meet at 9:30 pm"),
            ("meet at 9:30 pm", "Meet at 9:30 pm"),
            ("meet at 9-30 pm", "Meet at 9:30 pm"),
            ("meet at 930 PM", "Meet at 9:30 pm"),
            ("meet at 1145 a m", "Meet at 11:45 am"),
            ("meet at 09:05 am", "Meet at 9:05 am"),
            ("meet at nine thirty pm", "Meet at 9:30 pm"),
            ("meet at nine forty five a m", "Meet at 9:45 am"),
            ("meet at nine oh five pm", "Meet at 9:05 pm"),
            ("meet at twelve p m", "Meet at 12:00 pm"),
            ("meet at 9 p.m.", "Meet at 9:00 pm."),
            ("at 9 a.m. tomorrow", "At 9:00 am tomorrow"),
            ("at 9.30 p.m., then leave", "At 9:30 pm, then leave"),
            ("come at 9 a.m. Bring lunch.", "Come at 9:00 am. Bring lunch."),
            ("at 9 am I have a meeting", "At 9:00 am I have a meeting"),
            ("from 9 am to 5 30 pm", "From 9:00 am to 5:30 pm"),
        ] {
            assert_eq!(t(said), typed, "{said}");
        }
        assert_eq!(clean("call at 9.30 p.m.", &line()).text, "call at 9:30 pm");
    }

    #[test]
    fn numbers_that_are_not_a_clock_time_are_left_alone() {
        for (said, typed) in [
            ("version 9.30 is out", "Version 9.30 is out"),
            ("the score was 9 30", "The score was 9 30"),
            ("it costs 500 pm", "It costs 500 pm"),
            ("see item 13 pm", "See item 13 pm"),
            ("it is 9.75 pm", "It is 9.75 pm"),
            ("number 9 am I right", "Number 9 am I right"),
            ("half past nine pm", "Half past 9 pm"),
            ("quarter to 9 pm", "Quarter to 9 pm"),
        ] {
            assert_eq!(t(said), typed, "{said}");
        }
    }

    #[test]
    fn command_words_inside_an_ordinary_sentence_are_typed() {
        for said in [
            "please delete that file",
            "can you delete that email for me",
            "do not scratch that surface",
            "I need to scratch that itch",
            "the lightning will strike that tower",
            "delete that, please",
            "I want to scratch that, honestly",
            "Look. Scratch that spot for me.",
        ] {
            let c = clean(said, &doc());
            assert!(!c.scratch_previous, "{said}");
            assert_eq!(c.text.to_lowercase(), said.to_lowercase(), "{said}");
        }
    }

    #[test]
    fn scratch_that_after_a_pause_still_drops_what_came_before() {
        for said in [
            "meet at five, scratch that, meet at six",
            "Meet at five. Scratch that. Meet at six.",
            "Scratch that, meet at six",
        ] {
            assert!(t(said).to_lowercase().starts_with("meet at six"), "{said}: {}", t(said));
        }
        assert_eq!(t("hello world, scratch that"), "");
    }

    #[test]
    fn a_correction_needs_its_pauses() {
        for said in [
            "I said no, wait for me",
            "please wait, no one is here yet",
            "I am sorry I mean it",
            "wait, no",
            "I told him, no wait here",
        ] {
            assert_eq!(t(said).to_lowercase(), said.to_lowercase(), "{said}");
        }
        assert_eq!(t("send it to Bob, no, wait, send it to Alice"), "Send it to Alice");
        assert_eq!(t("see you tomorrow, sorry I mean on friday"), "On Friday");
    }

    #[test]
    fn punctuation_words_after_an_article_or_before_of_are_ordinary_words() {
        for said in [
            "the car came to a full stop",
            "put a comma after the name",
            "there is a question mark over the plan",
            "there is a big question mark over it",
            "we launched a new line of products",
            "read the next line of the poem",
            "start a new paragraph in your essay",
            "that is a bullet point worth making",
            "she added an exclamation mark",
            "his new line of work",
            "new line of products",
        ] {
            let mut want = said.to_string();
            want[..1].make_ascii_uppercase();
            assert_eq!(t(said), want, "{said}");
        }
        assert_eq!(t("send the report comma then call"), "Send the report, then call");
        assert_eq!(t("thanks for the update full stop"), "Thanks for the update.");
        assert_eq!(t("first line new paragraph second line"), "First line\n\nSecond line");
    }

    #[test]
    fn units_and_capital_words_that_look_like_fillers_stay() {
        assert_eq!(t("it is 5 mm thick"), "It is 5 mm thick");
        assert_eq!(t("use a 12 mm bolt"), "Use a 12 mm bolt");
        assert_eq!(t("the screen is five mm off"), "The screen is 5 mm off");
        assert_eq!(t("take him to the ER now"), "Take him to the ER now");
        assert_eq!(t("the MM college is closed"), "The MM college is closed");
        assert_eq!(t("mm I agree"), "I agree");
        assert_eq!(t("so er I think"), "So I think");
        assert_eq!(t("Um... hello"), "Hello");
    }

    #[test]
    fn what_the_engine_wrote_is_not_cut_off() {
        for said in [
            "It was (really) good",
            "He said \"hello\" to me",
            "He said \u{201C}hello\u{201D} to me",
            "Wait - I am coming",
            "Wait \u{2014} I am coming",
            "So... what happened",
            "It's 50% off, \u{1F600}",
            "The 'best' one",
            "These are James' keys",
            "It is -5 degrees",
            "Use [brackets] and {braces} here",
            "\u{C28}\u{C3E}\u{C15}\u{C41} \u{C30}\u{C47}\u{C2A}\u{C41} \u{C15}\u{C3E}\u{C32}\u{C4D} \u{C1A}\u{C47}\u{C2F}\u{C3F}",
            "\u{915}\u{932} \u{92B}\u{93C}\u{94B}\u{928} \u{915}\u{930}\u{928}\u{93E}",
        ] {
            assert_eq!(t(said), said, "{said}");
        }
        assert_eq!(t("\"hello\" she said"), "\"Hello\" she said");
        assert_eq!(t("(maybe) later"), "(Maybe) later");
        assert_eq!(t("- hello"), "- Hello");
        assert_eq!(t("3rd floor"), "3rd floor");
        for junk in ["'", "\"", "...", "-", "( )"] {
            assert_eq!(t(junk), "", "{junk}");
        }
        assert!(ends_sentence("He said \"go.\""));
        assert!(!ends_sentence("the \"best\""));
    }

    #[test]
    fn the_dictionary_still_works_next_to_quotes_and_brackets() {
        let ctx = Ctx { at_sentence_start: true, single_line: false, dictionary: vec![("zinc".into(), "Zync".into())] };
        assert_eq!(clean("open (zinc) and \"zinc\"", &ctx).text, "Open (Zync) and \"Zync\"");
    }

    #[test]
    fn one_line_targets_lose_the_trailing_period_only() {
        assert_eq!(clean("search for cats.", &line()).text, "search for cats");
        assert_eq!(clean("hello. how are you.", &line()).text, "hello. How are you");
        assert_eq!(clean("see you at 5", &line()).text, "see you at 5");
    }

    #[test]
    fn dictionary_replaces_whole_words_case_insensitively() {
        let ctx = Ctx {
            at_sentence_start: true,
            single_line: false,
            dictionary: vec![("zinc".into(), "Zync".into()), ("nexus".into(), "NEXUS".into())],
        };
        assert_eq!(clean("open the zinc repo", &ctx).text, "Open the Zync repo");
        assert_eq!(clean("zincing is not zinc", &ctx).text, "Zincing is not Zync");
    }

    #[test]
    fn cleaning_twice_does_not_change_the_words() {
        for s in ["Hello world", "Dear Sam,\nThanks.", "Meet at 5 pm", "He said \"hi\"", "one. two"] {
            let once = clean(s, &doc()).text;
            assert_eq!(words_of(&once), words_of(&clean(&once, &doc()).text), "{s}");
        }
    }

    #[test]
    fn empty_and_junk_never_panic() {
        for s in ["", "   ", ".", "comma", "new line", "scratch", "no wait", "um um um", "'", "🙂", ",,,", "scratch that scratch that"] {
            let _ = clean(s, &doc());
            let _ = clean(s, &line());
        }
    }

    #[test]
    fn ends_sentence_detects_the_continuation_state() {
        assert!(ends_sentence("Done."));
        assert!(ends_sentence("Line\n"));
        assert!(ends_sentence(""));
        assert!(!ends_sentence("and then"));
    }

    const CORPUS: &str = include_str!("../tests/fixtures/dictation_corpus.tsv");

    struct CorpusRow<'a> {
        line_no: usize,
        spoken: &'a str,
        expected: String,
        mode: &'a str,
        doubt: bool,
    }

    fn test_dict() -> Vec<(String, String)> {
        vec![
            ("zinc".into(), "Zync".into()),
            ("nexus".into(), "NEXUS".into()),
            ("github".into(), "GitHub".into()),
            ("vscode".into(), "VS Code".into()),
            ("tauri".into(), "Tauri".into()),
        ]
    }

    fn ctx_for_mode(mode: &str) -> Ctx {
        match mode {
            "multi" => doc(),
            "oneline" => line(),
            "dict" => Ctx {
                at_sentence_start: true,
                single_line: false,
                dictionary: test_dict(),
            },
            other => panic!("Unknown corpus mode: {other}"),
        }
    }

    fn parse_corpus(raw: &str) -> Vec<CorpusRow<'_>> {
        let mut rows = Vec::new();
        for (idx, line) in raw.lines().enumerate() {
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            assert!(
                parts.len() >= 3,
                "Line {} in dictation_corpus.tsv has fewer than 3 columns: {:?}",
                idx + 1,
                line
            );
            let spoken = parts[0];
            let expected = parts[1].replace("\\n", "\n");
            let mode = parts[2].trim();
            let doubt = parts.get(3).map_or(false, |d| d.trim() == "doubt");
            rows.push(CorpusRow {
                line_no: idx + 1,
                spoken,
                expected,
                mode,
                doubt,
            });
        }
        rows
    }

    #[test]
    fn corpus_has_at_least_150_pairs() {
        let rows = parse_corpus(CORPUS);
        assert!(
            rows.len() >= 150,
            "Corpus must have at least 150 pairs, found {}",
            rows.len()
        );
    }

    #[test]
    fn corpus_doubt_lines_fewer_than_20() {
        let rows = parse_corpus(CORPUS);
        let doubt_count = rows.iter().filter(|r| r.doubt).count();
        assert!(
            doubt_count < 20,
            "Expected fewer than 20 doubt lines, found {doubt_count}"
        );
    }

    #[test]
    fn corpus_150_pairs_match() {
        let rows = parse_corpus(CORPUS);
        let total = rows.len();
        let mut mismatches = Vec::new();

        for row in &rows {
            let ctx = ctx_for_mode(row.mode);
            let actual = clean(row.spoken, &ctx).text;
            if actual != row.expected {
                mismatches.push((row.line_no, row.spoken, row.expected.clone(), actual));
            }
        }

        if !mismatches.is_empty() {
            let passed = total - mismatches.len();
            let mut msg = format!("\n{passed}/{total} passed ({} mismatches):\n", mismatches.len());
            msg.push_str(&format!("{:<6} | {:<35} | {:<30} | {:<30}\n", "Line", "Spoken", "Expected", "Actual"));
            msg.push_str(&format!("{:-<6}-+-{:-<35}-+-{:-<30}-+-{:-<30}\n", "", "", "", ""));
            for (line_no, spoken, expected, actual) in &mismatches {
                msg.push_str(&format!(
                    "{:<6} | {:<35} | {:<30} | {:<30}\n",
                    line_no, spoken, expected, actual
                ));
            }
            panic!("{msg}");
        }
    }
}
