//! Heartbeat and schedules (plan 210, P2): one slow beat that runs what the owner scheduled, today the morning digest.
//!
//! **Rules**
//! * A schedule exists only because the owner added it (Command Hub, Memory). Nothing that arrives from outside (mail,
//!   WhatsApp, Telegram, the local webhook, a tool server) can create or change one, and a test reads those sources to
//!   keep it so.
//! * A trigger kind has no side effect beyond showing and speaking a summary: there is no "send" kind.
//! * An occurrence is taken once per local day, written to disk BEFORE anything runs (`Store::schedule_claim`). A restart,
//!   a clock set back or a failed write can never run the same day twice, and a failed write runs nothing.
//! * Wall-clock minutes, a lateness window (a laptop asleep at the set time still gets one run when it wakes, up to four
//!   hours late, then the day is skipped), at most one run per schedule per beat.
//! * While Focus Mode is on, nothing is taken, so the occurrence is still there when it ends.
//! * Showing is separate from taking: the digest waits for the owner to be at the PC, out of a meeting, and is marked
//!   delivered only once its card is open. It is offered again at the next presence the same day, never on a later day.
//!
//! The 30 s timetable reminders (`memcore::scheduler`) keep their own timer: a reminder minute must not wait for a
//! 60 s beat, and the mail and WhatsApp watchers keep their own faster polling.

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use crate::memcore::agenda::AgendaItem;
use crate::memcore::briefing::{self, MailItem};
use crate::memcore::store::{EntityRecord, ScheduleRow, Store};

/// The beat. A digest minute is checked once a minute.
pub const TICK_SECS: u64 = 60;
/// More schedules than this are refused: it is a digest, not a calendar.
pub const MAX_SCHEDULES: usize = 8;
const MAX_ID_CHARS: usize = 40;
/// A card that will not open is tried this many times, then given up for the day.
const MAX_DELIVERY_TRIES: u32 = 3;
/// At most this many failing things are named in the digest.
const MAX_FAILING: usize = 3;

// ─── The pure core ─────────────────────────────────────────────────────

/// What a schedule does when its time comes. A new kind needs a decision here; text from the store that names no known
/// kind never runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    MorningDigest,
    Unknown,
}

impl Trigger {
    pub fn parse(s: &str) -> Trigger {
        match s {
            "morning_digest" => Trigger::MorningDigest,
            _ => Trigger::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Trigger::MorningDigest => "morning_digest",
            Trigger::Unknown => "unknown",
        }
    }

    /// Minutes after the set time during which a late start still runs it.
    fn window_min(self) -> u16 {
        match self {
            Trigger::MorningDigest => 240,
            Trigger::Unknown => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub id: String,
    pub trigger: Trigger,
    /// 0 = Monday … 6 = Sunday.
    pub days: Vec<u8>,
    /// Local minute of the day.
    pub minute: u16,
    pub enabled: bool,
    /// The local day whose occurrence was taken (`YYYY-MM-DD`).
    pub last_date: Option<String>,
    pub delivered_date: Option<String>,
}

impl Schedule {
    pub fn from_row(r: &ScheduleRow) -> Schedule {
        let mut days: Vec<u8> = r.days.split(',').filter_map(|d| d.trim().parse::<u8>().ok()).filter(|d| *d <= 6).collect();
        days.sort_unstable();
        days.dedup();
        Schedule {
            id: r.id.clone(),
            trigger: Trigger::parse(&r.trigger_kind),
            days,
            minute: r.minute.min(1439),
            enabled: r.enabled,
            last_date: r.last_date.clone(),
            delivered_date: r.delivered_date.clone(),
        }
    }
}

/// The local clock at one beat: the day, its weekday (0 = Monday) and the minute of the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalNow {
    pub date: String,
    pub weekday0: u8,
    pub minute: u16,
}

fn local_now() -> LocalNow {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    LocalNow {
        date: now.format("%Y-%m-%d").to_string(),
        weekday0: now.weekday().num_days_from_monday() as u8,
        minute: (now.hour() * 60 + now.minute()) as u16,
    }
}

/// The schedules whose occurrence is to be taken now: on, a known kind, today's weekday, at or after the set minute but
/// inside the lateness window, and no occurrence taken for this day or a later one. Each id at most once. Pure.
pub fn due(schedules: &[Schedule], now: &LocalNow) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in schedules {
        let late = now.minute.checked_sub(s.minute);
        let in_window = matches!(late, Some(l) if l <= s.trigger.window_min());
        // ISO dates order like the days they name: a clock set back never looks "new"
        let fresh_day = s.last_date.as_deref().map_or(true, |d| d < now.date.as_str());
        if s.enabled && s.trigger != Trigger::Unknown && s.days.contains(&now.weekday0) && in_window && fresh_day && !out.contains(&s.id) {
            out.push(s.id.clone());
        }
    }
    out
}

/// The schedules taken today whose result has not been shown yet. Pure.
pub fn undelivered(schedules: &[Schedule], now: &LocalNow) -> Vec<String> {
    schedules
        .iter()
        .filter(|s| {
            s.enabled
                && s.trigger != Trigger::Unknown
                && s.last_date.as_deref() == Some(now.date.as_str())
                && s.delivered_date.as_deref() != Some(now.date.as_str())
        })
        .map(|s| s.id.clone())
        .collect()
}

/// May a result be shown now: someone is at the PC and no meeting is on. Pure.
pub fn deliver_ok(present: bool, meeting: bool) -> bool {
    present && !meeting
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Done,
    Retry,
    GiveUp,
}

/// What follows an attempt to open the card. Speaking alone never counts as delivered: a line that only expired as a
/// card was not heard. Pure.
pub fn after_try(card_opened: bool, tries: u32) -> Delivery {
    if card_opened {
        Delivery::Done
    } else if tries >= MAX_DELIVERY_TRIES {
        Delivery::GiveUp
    } else {
        Delivery::Retry
    }
}

/// Check what the owner asked for. Pure.
pub fn check_new(id: &str, trigger: &str, days: &[u8], minute: u16, existing: &[Schedule]) -> Result<(String, Trigger, Vec<u8>), String> {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > MAX_ID_CHARS || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Err("A schedule name is 1 to 40 letters, digits, - or _.".into());
    }
    let kind = Trigger::parse(trigger);
    if kind == Trigger::Unknown {
        return Err("That kind of schedule does not exist.".into());
    }
    let mut days: Vec<u8> = days.to_vec();
    days.sort_unstable();
    days.dedup();
    if days.is_empty() || days.iter().any(|d| *d > 6) {
        return Err("Pick at least one day, Monday to Sunday.".into());
    }
    if minute > 1439 {
        return Err("The time must be inside one day.".into());
    }
    if !existing.iter().any(|s| s.id == id) && existing.len() >= MAX_SCHEDULES {
        return Err(format!("At most {MAX_SCHEDULES} schedules."));
    }
    Ok((id.to_string(), kind, days))
}

// ─── The digest ────────────────────────────────────────────────────────

pub struct DigestInput {
    pub hour: u32,
    pub name: Option<String>,
    pub friend: bool,
    pub events: Vec<AgendaItem>,
    /// Open mail not yet told (same "told" book as the boot briefing).
    pub mail: Vec<MailItem>,
    /// Noun phrases: "the build in zync".
    pub failing: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub struct Digest {
    pub spoken: String,
    pub card_md: String,
    /// Mail keys this digest tells about: marked told once it is shown.
    pub told: Vec<String>,
}

/// What is failing, from the build and deploy book. Pure.
pub fn failing_lines(records: &[EntityRecord]) -> Vec<String> {
    let mut failing: Vec<&EntityRecord> = records.iter().filter(|r| r.failing).collect();
    failing.sort_by_key(|r| r.since_ms);
    failing
        .into_iter()
        .filter_map(|r| {
            let (rest, kind) = r.id.rsplit_once(':')?;
            let (service, project) = rest.split_once(':')?;
            if project.trim().is_empty() {
                return None;
            }
            match kind {
                "build" => Some(format!("the build in {project}")),
                "deploy" => Some(format!("the {service} deploy of {project}")),
                "pr" => Some(format!("a pull request in {project}")),
                _ => None,
            }
        })
        .take(MAX_FAILING)
        .collect()
}

/// The digest, or `None` when there is nothing true to say (it then stays silent). Pure.
pub fn build_digest(i: &DigestInput) -> Option<Digest> {
    if i.events.is_empty() && i.mail.is_empty() && i.failing.is_empty() {
        return None;
    }
    let mut spoken = briefing::hello_line(i.hour, i.name.as_deref(), i.friend);
    if let Some(first) = i.events.first() {
        let when = if first.all_day { "all day".to_string() } else { format!("at {}", first.when_label) };
        spoken.push_str(&if i.events.len() == 1 {
            format!(" You have one event today: {} {when}.", first.summary)
        } else {
            format!(" You have {} events today; the first is {} {when}.", i.events.len(), first.summary)
        });
    }
    if !i.failing.is_empty() {
        spoken.push_str(&format!(" Failing right now: {}.", i.failing.join(" and ")));
    }
    let open: Vec<String> = i.mail.iter().map(briefing::mail_line).collect();
    match open.len() {
        0 => {}
        1 => spoken.push_str(&format!(" One mail needs you: {}.", open[0])),
        n => spoken.push_str(&format!(" {n} mails need you. First: {}.", open[0])),
    }
    let mut md = String::from("## Your morning digest\n\n");
    if !i.events.is_empty() {
        md.push_str("### Today's calendar\n");
        for e in &i.events {
            md.push_str(&format!("- {} — {}\n", briefing::md_escape(&e.summary), e.when_label));
        }
        md.push('\n');
    }
    if !i.failing.is_empty() {
        md.push_str("### Failing\n");
        for f in &i.failing {
            md.push_str(&format!("- {}\n", briefing::md_escape(f)));
        }
        md.push('\n');
    }
    if !open.is_empty() {
        md.push_str(&format!("### Open mail ({})\n", open.len()));
        for o in &open {
            md.push_str(&format!("- {}\n", briefing::md_escape(o)));
        }
        md.push('\n');
    }
    Some(Digest { spoken, card_md: md, told: i.mail.iter().filter_map(|m| m.key.clone()).collect() })
}

// ─── Taking occurrences ────────────────────────────────────────────────

fn load(store: &Store) -> Vec<Schedule> {
    store.schedule_rows().iter().map(Schedule::from_row).collect()
}

/// Take every occurrence that is due now. Each is on disk before its id is returned: nothing may run for an occurrence
/// that was not taken. Returns the taken ids.
pub fn claim_due(store: &Store, now: &LocalNow) -> Vec<String> {
    let schedules = load(store);
    due(&schedules, now).into_iter().filter(|id| store.schedule_claim(id, &now.date)).collect()
}

/// One beat's decisions, apart from the clock and the screen: which taken digests now wait to be shown. While Focus Mode
/// is on nothing is taken (the occurrence is still there when it ends); otherwise what is due is taken and written to
/// disk first, and only then is the list of what waits worked out, so nothing waits that was not taken.
pub fn plan_beat(store: &Store, now: &LocalNow, focus: bool) -> Vec<String> {
    if focus {
        return Vec::new();
    }
    for id in claim_due(store, now) {
        tracing::info!("heartbeat: '{id}' taken for {}", now.date);
    }
    undelivered(&load(store), now)
}

// ─── Showing it ────────────────────────────────────────────────────────

static TRIES: std::sync::Mutex<Vec<(String, String, u32)>> = std::sync::Mutex::new(Vec::new());

fn count_try(id: &str, date: &str) -> u32 {
    let mut g = TRIES.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(_, d, _)| d == date);
    match g.iter_mut().find(|(i, _, _)| i == id) {
        Some(t) => {
            t.2 += 1;
            t.2
        }
        None => {
            g.push((id.to_string(), date.to_string(), 1));
            1
        }
    }
}

fn meeting_on<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<std::sync::Arc<crate::meeting_detect::MeetingState>>().map(|m| m.should_suppress_tts()).unwrap_or(false)
}

async fn gather<R: Runtime>(app: &AppHandle<R>, dir: &std::path::Path) -> DigestInput {
    use chrono::Timelike;
    let events = if crate::memcore::flag(dir, "memcoreMail", true) { briefing::today_events().await } else { vec![] };
    let d = dir.to_path_buf();
    let mail = tauri::async_runtime::spawn_blocking(move || briefing::untold_open_mail(&d)).await.unwrap_or_default();
    let failing = crate::memcore::with_store(dir, |s| failing_lines(&s.entities_load())).unwrap_or_default();
    DigestInput {
        hour: chrono::Local::now().hour(),
        name: crate::memory::read_user_profile(dir).and_then(|p| p.name),
        friend: crate::persona::is_friend(&crate::commands::read_persona_mode(app)),
        events,
        mail,
        failing,
    }
}

/// Show one taken digest: its card first (that is what counts as delivered), then one spoken line through the policy.
async fn deliver<R: Runtime>(app: &AppHandle<R>, dir: &std::path::Path, id: &str, date: &str) {
    let digest = build_digest(&gather(app, dir).await);
    let Some(digest) = digest else {
        // nothing true to say: the day is done, with no card and no line
        crate::memcore::with_store(dir, |s| s.schedule_mark_delivered(id, date));
        tracing::info!("heartbeat: '{id}' has nothing to say today");
        return;
    };
    let card = crate::commands::show_sidebar_with_content(app.clone(), "Your morning digest".to_string(), digest.card_md.clone()).await;
    let tries = count_try(id, date);
    match after_try(card.is_ok(), tries) {
        Delivery::Done => {
            crate::memcore::with_store(dir, |s| s.schedule_mark_delivered(id, date));
            briefing::mark_told(dir, &digest.told);
            crate::proactive_policy::submit(app, format!("digest_{id}_{date}"), digest.spoken, crate::google::types::AlertUrgency::Medium);
            tracing::info!("heartbeat: '{id}' shown for {date}");
        }
        Delivery::Retry => tracing::warn!("heartbeat: the digest card did not open ({:?}); trying again at the next beat", card.err()),
        Delivery::GiveUp => {
            crate::memcore::with_store(dir, |s| s.schedule_mark_delivered(id, date));
            tracing::warn!("heartbeat: the digest card would not open; '{id}' is given up for {date}");
        }
    }
}

/// One beat: take what is due, then show what is taken and waiting.
async fn tick<R: Runtime>(app: &AppHandle<R>) {
    let Ok(dir) = app.path().app_data_dir() else { return };
    if !crate::memcore::enabled(&dir) {
        return;
    }
    let now = local_now();
    // Focus Mode (the camera pointer) on: nothing is taken or shown, the occurrence stays for when it ends
    let focus = crate::focus_mode::paused();
    let waiting = crate::memcore::with_store(&dir, |s| plan_beat(s, &now, focus)).unwrap_or_default();
    if waiting.is_empty() || !deliver_ok(crate::proactive_policy::someone_is_here(), meeting_on(app)) {
        return;
    }
    for id in waiting {
        deliver(app, &dir, &id, &now.date).await;
    }
}

/// Start the beat. Cheap while there are no schedules: one small read a minute.
pub fn start<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(TICK_SECS)).await;
            tick(&app).await;
        }
    });
}

// ─── What the Command Hub calls ────────────────────────────────────────

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    pub id: String,
    pub trigger: String,
    pub days: Vec<u8>,
    pub minute: u16,
    /// A row whose kind this version does not know is listed, switched off.
    pub enabled: bool,
    pub known: bool,
    pub last_date: Option<String>,
    pub delivered_date: Option<String>,
}

#[tauri::command]
pub fn schedules_list<R: Runtime>(app: AppHandle<R>) -> Result<Vec<ScheduleView>, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let rows = crate::memcore::with_store(&dir, |s| s.schedule_rows()).ok_or("My memory is switched off.")?;
    Ok(rows
        .iter()
        .map(Schedule::from_row)
        .map(|s| ScheduleView {
            known: s.trigger != Trigger::Unknown,
            enabled: s.enabled && s.trigger != Trigger::Unknown,
            id: s.id,
            trigger: s.trigger.as_str().to_string(),
            days: s.days,
            minute: s.minute,
            last_date: s.last_date,
            delivered_date: s.delivered_date,
        })
        .collect())
}

#[tauri::command]
pub fn schedules_set<R: Runtime>(app: AppHandle<R>, id: String, trigger: String, days: Vec<u8>, minute: u16, enabled: bool) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::memcore::with_store(&dir, |s| {
        let (id, kind, days) = check_new(&id, &trigger, &days, minute, &load(s))?;
        let row = ScheduleRow {
            id,
            trigger_kind: kind.as_str().to_string(),
            days: days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(","),
            minute,
            enabled,
            last_date: None,
            delivered_date: None,
        };
        if s.schedule_put(&row) {
            Ok(())
        } else {
            Err("I could not save that.".to_string())
        }
    })
    .ok_or_else(|| "My memory is switched off.".to_string())?
}

#[tauri::command]
pub fn schedules_remove<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    crate::memcore::with_store(&dir, |s| {
        s.schedule_remove(id.trim());
    })
    .ok_or_else(|| "My memory is switched off.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memcore::crypto::Key;
    use std::path::PathBuf;

    const KEY: Key = [5u8; 32];

    fn sched(id: &str, days: &[u8], minute: u16) -> Schedule {
        Schedule { id: id.into(), trigger: Trigger::MorningDigest, days: days.to_vec(), minute, enabled: true, last_date: None, delivered_date: None }
    }

    fn at(date: &str, weekday0: u8, minute: u16) -> LocalNow {
        LocalNow { date: date.into(), weekday0, minute }
    }

    const NINE: u16 = 9 * 60;

    // ── when it is due ──

    #[test]
    fn it_is_due_from_the_set_minute_and_not_before() {
        let s = vec![sched("d", &[0, 1, 2, 3, 4], NINE)];
        assert!(due(&s, &at("2026-12-02", 2, NINE - 1)).is_empty());
        assert_eq!(due(&s, &at("2026-12-02", 2, NINE)), vec!["d".to_string()]);
    }

    #[test]
    fn a_day_is_taken_once() {
        let mut s = vec![sched("d", &[0, 1, 2, 3, 4], NINE)];
        s[0].last_date = Some("2026-12-02".into());
        assert!(due(&s, &at("2026-12-02", 2, NINE + 30)).is_empty());
        assert_eq!(due(&s, &at("2026-12-03", 3, NINE)), vec!["d".to_string()], "the next day is new");
    }

    #[test]
    fn a_laptop_asleep_at_the_time_runs_it_once_on_waking_inside_the_window_and_skips_it_after() {
        let s = vec![sched("d", &[2], NINE)];
        assert_eq!(due(&s, &at("2026-12-02", 2, NINE + 239)).len(), 1, "four hours late is still in time");
        assert_eq!(due(&s, &at("2026-12-02", 2, NINE + 240)).len(), 1);
        assert!(due(&s, &at("2026-12-02", 2, NINE + 241)).is_empty(), "later than that the day is skipped");
    }

    #[test]
    fn only_the_chosen_weekdays_run() {
        let s = vec![sched("d", &[0, 1, 2, 3, 4], NINE)];
        assert!(due(&s, &at("2026-12-05", 5, NINE)).is_empty());
        assert!(due(&s, &at("2026-12-06", 6, NINE)).is_empty());
        assert_eq!(due(&s, &at("2026-12-04", 4, NINE)).len(), 1);
    }

    #[test]
    fn a_skipped_or_repeated_local_hour_still_runs_once() {
        // 02:30 does not exist on the spring day: at 03:05 it is 35 minutes late
        let skipped = vec![sched("d", &[6], 2 * 60 + 30)];
        assert_eq!(due(&skipped, &at("2026-03-29", 6, 3 * 60 + 5)).len(), 1);
        // 01:30 happens twice on the autumn day: the second pass finds the day already taken
        let mut twice = vec![sched("d", &[6], 60 + 30)];
        assert_eq!(due(&twice, &at("2026-10-25", 6, 60 + 31)).len(), 1);
        twice[0].last_date = Some("2026-10-25".into());
        assert!(due(&twice, &at("2026-10-25", 6, 60 + 31)).is_empty());
    }

    #[test]
    fn a_clock_set_back_never_runs_a_day_again() {
        let mut s = vec![sched("d", &[0, 1, 2, 3, 4, 5, 6], NINE)];
        s[0].last_date = Some("2026-12-02".into());
        assert!(due(&s, &at("2026-12-01", 1, NINE + 5)).is_empty(), "yesterday's date after today was taken");
        assert!(due(&s, &at("2026-12-02", 2, NINE + 5)).is_empty());
    }

    #[test]
    fn off_unknown_and_duplicate_schedules_do_not_run() {
        let mut off = sched("a", &[2], NINE);
        off.enabled = false;
        let mut unknown = sched("b", &[2], NINE);
        unknown.trigger = Trigger::Unknown;
        let twin = vec![sched("c", &[2], NINE), sched("c", &[2], NINE)];
        assert!(due(&[off, unknown], &at("2026-12-02", 2, NINE)).is_empty());
        assert_eq!(due(&twin, &at("2026-12-02", 2, NINE)), vec!["c".to_string()], "at most one run per schedule per beat");
        assert_eq!(Trigger::parse("send_everything"), Trigger::Unknown);
        let from_row = Schedule::from_row(&ScheduleRow {
            id: "x".into(),
            trigger_kind: "from_a_newer_version".into(),
            days: "0,1,9,x".into(),
            minute: 5000,
            enabled: true,
            last_date: None,
            delivered_date: None,
        });
        assert_eq!((from_row.trigger, from_row.days.clone(), from_row.minute), (Trigger::Unknown, vec![0, 1], 1439));
    }

    // ── showing it ──

    #[test]
    fn what_was_taken_today_and_not_shown_is_offered_again_only_today() {
        let mut s = vec![sched("d", &[2], NINE)];
        s[0].last_date = Some("2026-12-02".into());
        assert_eq!(undelivered(&s, &at("2026-12-02", 2, NINE + 90)), vec!["d".to_string()]);
        assert!(undelivered(&s, &at("2026-12-03", 3, NINE + 90)).is_empty(), "not the next day");
        s[0].delivered_date = Some("2026-12-02".into());
        assert!(undelivered(&s, &at("2026-12-02", 2, NINE + 90)).is_empty());
    }

    #[test]
    fn a_digest_counts_as_shown_only_when_its_card_opened() {
        assert_eq!(after_try(true, 1), Delivery::Done);
        assert_eq!(after_try(false, 1), Delivery::Retry);
        assert_eq!(after_try(false, MAX_DELIVERY_TRIES), Delivery::GiveUp);
        assert!(deliver_ok(true, false));
        assert!(!deliver_ok(false, false), "nobody at the PC");
        assert!(!deliver_ok(true, true), "a meeting is on");
    }

    #[test]
    fn the_digest_names_the_calendar_the_failures_and_the_mail_and_stays_silent_when_empty() {
        let mut i = DigestInput { hour: 9, name: Some("Lakshya".into()), friend: false, events: vec![], mail: vec![], failing: vec![] };
        assert_eq!(build_digest(&i), None);
        i.events = vec![AgendaItem { summary: "Standup".into(), all_day: false, start_epoch: 0, end_epoch: 0, when_label: "10 AM".into() }];
        i.failing = vec!["the build in zync".into(), "the vercel deploy of site".into()];
        i.mail = vec![MailItem {
            sender: "Prof".into(),
            subject: "Exam".into(),
            deadline: Some("Friday 5 PM".into()),
            category: None,
            explain: None,
            key: Some("mail:a1".into()),
        }];
        let d = build_digest(&i).unwrap();
        assert!(d.spoken.starts_with("Good morning"), "{}", d.spoken);
        assert!(d.spoken.contains("one event today: Standup at 10 AM"), "{}", d.spoken);
        assert!(d.spoken.contains("Failing right now: the build in zync and the vercel deploy of site."), "{}", d.spoken);
        assert!(d.spoken.contains("One mail needs you:"), "{}", d.spoken);
        assert!(d.card_md.starts_with("## Your morning digest"));
        assert!(d.card_md.contains("### Failing") && d.card_md.contains("### Today's calendar") && d.card_md.contains("### Open mail (1)"));
        assert_eq!(d.told, vec!["mail:a1".to_string()]);
    }

    #[test]
    fn failing_things_are_read_from_the_book_oldest_first_and_capped() {
        let rec = |id: &str, failing: bool, since: u64| EntityRecord {
            id: id.into(),
            failing,
            since_ms: since,
            fail_count: 1,
            last_ref: String::new(),
            spoken_failure: false,
            last_spoken_ms: 0,
            last_seen_ms: 0,
        };
        let book = vec![
            rec("github:zync:build", true, 20),
            rec("vercel:site:deploy", true, 10),
            rec("github:ok:build", false, 5),
            rec("github:repo:pr", true, 30),
            rec("github:more:build", true, 40),
            rec("nonsense", true, 1),
        ];
        assert_eq!(failing_lines(&book), vec!["the vercel deploy of site", "the build in zync", "a pull request in repo"]);
    }

    // ── what the owner may ask for ──

    #[test]
    fn a_schedule_request_is_checked() {
        let none: Vec<Schedule> = vec![];
        assert_eq!(check_new("morning", "morning_digest", &[4, 0, 0], NINE, &none), Ok(("morning".into(), Trigger::MorningDigest, vec![0, 4])));
        assert!(check_new("", "morning_digest", &[0], NINE, &none).is_err());
        assert!(check_new("Bad Name", "morning_digest", &[0], NINE, &none).is_err());
        assert!(check_new(&"a".repeat(41), "morning_digest", &[0], NINE, &none).is_err());
        assert!(check_new("a", "send_message", &[0], NINE, &none).is_err(), "there is no kind that sends anything");
        assert!(check_new("a", "morning_digest", &[], NINE, &none).is_err());
        assert!(check_new("a", "morning_digest", &[7], NINE, &none).is_err());
        assert!(check_new("a", "morning_digest", &[0], 1440, &none).is_err());
        let full: Vec<Schedule> = (0..MAX_SCHEDULES).map(|n| sched(&format!("s{n}"), &[0], NINE)).collect();
        assert!(check_new("new", "morning_digest", &[0], NINE, &full).is_err());
        assert!(check_new("s3", "morning_digest", &[0], NINE, &full).is_ok(), "changing one of them is fine");
    }

    #[test]
    fn nothing_that_arrives_from_outside_can_reach_the_schedules() {
        let outside = [
            ("telegram", include_str!("telegram.rs")),
            ("webhook", include_str!("webhook.rs")),
            ("mcp_client", include_str!("mcp_client.rs")),
            ("mailwatch", include_str!("memcore/mailwatch.rs")),
            ("wa", include_str!("memcore/wa.rs")),
            ("flows", include_str!("flows/live.rs")),
            ("orchestrator", include_str!("orchestrator.rs")),
            ("intent_parser", include_str!("intent_parser.rs")),
        ];
        for (name, src) in outside {
            assert!(!src.contains("heartbeat::"), "{name} must not touch the schedules");
        }
        // and the kinds have no side effect to send anything
        let all = [Trigger::MorningDigest, Trigger::Unknown];
        assert!(all.iter().all(|t| matches!(t.as_str(), "morning_digest" | "unknown")));
    }

    // ── on disk ──

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nexus_beat_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn row(id: &str, minute: u16) -> ScheduleRow {
        ScheduleRow { id: id.into(), trigger_kind: "morning_digest".into(), days: "0,1,2,3,4,5,6".into(), minute, enabled: true, last_date: None, delivered_date: None }
    }

    #[test]
    fn a_taken_day_is_not_taken_again_after_a_restart_and_a_later_day_is() {
        let d = dir("restart");
        let day = at("2026-12-02", 2, NINE + 5);
        {
            let s = Store::open(&d, Some(KEY)).unwrap();
            assert!(s.schedule_put(&row("d", NINE)));
            assert_eq!(claim_due(&s, &day), vec!["d".to_string()]);
            assert!(claim_due(&s, &day).is_empty(), "the same beat again");
        }
        let s = Store::open(&d, Some(KEY)).unwrap();
        assert!(claim_due(&s, &day).is_empty(), "after the restart");
        assert_eq!(undelivered(&load(&s), &day), vec!["d".to_string()], "taken and not shown: still waiting");
        assert!(s.schedule_mark_delivered("d", "2026-12-02"));
        drop(s);
        let s = Store::open(&d, Some(KEY)).unwrap();
        assert!(undelivered(&load(&s), &day).is_empty(), "shown stays shown");
        assert!(claim_due(&s, &at("2026-12-02", 2, NINE + 50)).is_empty());
        assert_eq!(claim_due(&s, &at("2026-12-03", 3, NINE)), vec!["d".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn focus_mode_takes_nothing_and_the_day_is_still_there_when_it_ends() {
        let d = dir("focus");
        let day = at("2026-12-02", 2, NINE + 5);
        let s = Store::open(&d, Some(KEY)).unwrap();
        assert!(s.schedule_put(&row("d", NINE)));
        assert!(plan_beat(&s, &day, true).is_empty());
        assert_eq!(s.schedule_rows()[0].last_date, None, "nothing was taken while it was on");
        assert_eq!(plan_beat(&s, &day, false), vec!["d".to_string()], "the first beat after it ends takes and offers it");
        assert_eq!(plan_beat(&s, &day, false), vec!["d".to_string()], "still waiting to be shown, not taken again");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_runs_for_an_occurrence_that_could_not_be_written_to_disk() {
        let d = dir("disk");
        let day = at("2026-12-02", 2, NINE);
        let s = Store::open(&d, Some(KEY)).unwrap();
        assert!(s.schedule_put(&row("d", NINE)));
        let file = d.join(crate::memcore::store::ENC_FILE);
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(file.join("in_the_way")).unwrap();
        assert!(claim_due(&s, &day).is_empty(), "no write, no run");
        assert!(undelivered(&load(&s), &day).is_empty(), "and nothing is waiting to be shown");
        assert!(plan_beat(&s, &day, false).is_empty(), "so a beat shows nothing either");
        std::fs::remove_dir_all(&file).unwrap();
        std::fs::write(&file, bytes).unwrap();
        assert_eq!(claim_due(&s, &day), vec!["d".to_string()], "the next beat can take it");
        let _ = std::fs::remove_dir_all(&d);
    }
}
