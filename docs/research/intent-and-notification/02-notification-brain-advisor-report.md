# Notification Brain & Proactive Policy: advisor report (latency + production readiness)

Written 2026-11-28 for brief `00-brief-and-plan.md` (sections 0, 2, 3, 4). I read the code on **`origin/main`**, not on the checked-out branch: `proactive_policy.rs`, `notify.rs`, `notify_brain.rs`, `notify_hub.rs`, `notify_toast.rs`, `memcore/mailwatch.rs`, `memcore/mailtriage.rs`, `memcore/mailwording.rs`, `memcore/github_watch.rs`, `memcore/wa.rs`, `memcore/resume.rs`, `watch_runner.rs`, `agent_watch.rs`, `google/sentinel.rs`, `meeting_detect.rs`, `focus_mode.rs`, `tts_cache_disk.rs`, `orchestrator::speak_line` / `speak_proactive_alert`, `docs/features/151-*`, `docs/testing/notification-brain-testing-and-research.md`, `docs/testing/runs/proactive-policy-timeline-20261122.md`, `docs/changes/157-160-*`.

How to read the numbers. **[code]** = taken directly from a constant or from control flow on `origin/main`. **[repo-measured]** = a number recorded in this repo's own run docs. **[cited]** = from a named external source. **[estimate]** = my reasoning, not measured. No benchmark here is invented. Where I give a number for the effect of a change, it is either arithmetic over **[code]** constants or labelled **[estimate]**.

---

## 0. Corrections to the brief (verified against `origin/main`)

| Brief says | What the code actually does |
|---|---|
| "Medium: >=20 s spoken gap, <=6/hour" | The 20 s gap (`MIN_GAP_MS`) and the 6/hour cap (`MAX_PER_HOUR`) cover **all non-Critical lines together (Medium and High)**, not Medium alone. An alert that hits the cap does **not** wait. It becomes a card with reason `rate_limited` (`Engine::run`). So six Medium lines in an hour turn a later **High** (exam hall ticket, database deletion warning) into a silent card. This is a real gap. See R8. |
| Medium speaks when nothing is going on | It also needs **`idle_ms >= 30 s` (`MEDIUM_IDLE_MS`)**. `idle_ms` counts time since the last interaction **with NEXUS** (`note_user_activity`: wake, hotkey, capture start), **not** OS keyboard/mouse input. Before the first interaction it is `u64::MAX/4`, so Medium counts as always idle after boot. A user typing hard in another app is "idle" as far as Medium is concerned. |
| "per-event-key 5-minute rolling cooldown" | Correct for Medium (`MEDIUM_KEY_COOLDOWN_MS = 300_000`; the window rolls from `last_ms`). High uses a **fixed** 2-minute window from `accepted_ms` (`HIGH_KEY_COOLDOWN_MS`). Critical and escalations bypass it. Keys sit in an LRU ring of 200 (`KEY_RING`). |
| "2 s ticker" | Correct (`start_ticker`: `sleep(2 s)`, a no-op when nothing is pending). But the ticker is **not** where latency comes from. The source poll loops are (section 3). |
| "meeting / focus mode / hand mode / ghost session / quiet mode hold Medium" | The engine's `Signals` are: `meeting` (`MeetingState::should_suppress_tts`), `focus` (`focus_mode::paused`, which covers Hand Mode), `working` (a Ghost **drill** running, an active orchestrator request, a pending turn, or a question NEXUS asked within the last 45 s), `user_speaking` (heard voice, or an open mic outside a Ghost session) and `nexus_speaking`. There is **no "quiet mode" signal** and **no Ghost-session signal** (only a drill counts). **Windows Do-Not-Disturb, Focus and presentation mode are not consulted for speech at all**, even though the toast path does query `SHQueryUserNotificationState` (`notify_toast.rs`). See R3. |
| "no replay harness (phase F)" | Partly wrong. `proactive_policy::timeline_tests` replays **seeded synthetic timelines** through the real `Engine` and asserts every promise on every spoken line: 300 timelines in CI, 1,000 for the record. `scripts/mutate-check.mjs` kills 14 of 14 policy mutations **[repo-measured, `docs/testing/runs/proactive-policy-timeline-20261122.md`]**. What is missing is a replay of **recorded** fixtures (real mail, WhatsApp and GitHub sequences plus signal traces) asserting the spoken transcript end to end through `mailwatch → notify → Engine`. |
| "no user feedback loop" | Partly wrong. There is a per-sender mail **mute** ("that's not important" → `mailwatch::mute_sender`, a pinned store fact, applied in `classify`) and a **snooze** IPC (`proactive_snooze`, 1–240 min). Missing: a per-event-key "stop telling me about this" for GitHub, WhatsApp and watch, dismissal of a card as a signal, and any feedback for non-mail sources. |
| "id-dedup bug class" | Still structurally present: `Engine.seen` is an **unbounded** `HashSet<String>` that keeps ids forever. WhatsApp, notify_brain and watchpower now mint unique ids (`*_timestamp`), so the set grows without bound for the whole session, and any future source that reuses an id is silenced for good. See checklist §4. |
| Sentinel overlap | Confirmed. `google/sentinel.rs` polls watched threads **every 15 s** and submits High through `speak_proactive_alert` → `proactive_policy::submit` with **no event key**. It is not deduplicated against `mailwatch`, which keys non-GitHub mail as `mail:thread:<id>`. |
| (not in brief) mail-side GitHub vs GitHub API overlap | Already handled well. GitHub-failure mail (`mailwording::github_failure_fact`) and the Actions watcher (`github_watch`) both feed `notify_brain::observe_fact`, one failed / still-failing / fixed state machine per entity, so the same CI failure arriving by mail and by API is spoken once. Keep. |
| Code comment `mailwatch.rs`: "Gmail push needs a Cloud Pub/Sub topic and a public HTTPS endpoint" | Half wrong. Gmail push works with a Pub/Sub **pull** subscription, which needs no public endpoint ("a webhook push … or a pull (that is, initiated by your app)", Gmail push guide **[cited]**). It still needs a GCP project and topic. See R1 (later option). |
| Code comment `notify_toast.rs`: "6 quiet time (Focus Session / Do Not Disturb)" | Not supported by Microsoft's documentation: `QUNS_QUIET_TIME` (6) is "the first hour after a new user logs into his or her account for the first time … also … after an operating system upgrade" **[cited]**. Whether Windows 11 DND ever reports 6 is undocumented. Do not rely on it. See R3. |

---

## 1. Verdict on the current design

### Keep (sound, grounded in the code)

1. **A pure engine with an injected clock and thin glue.** `Engine::{submit,tick}` are pure over `now_ms` and `Signals`, and all side effects sit in `execute`. This is why the timeline replay and mutation checks are possible. It matches how alerting systems separate routing from delivery (Alertmanager's grouping/inhibition config versus receivers **[cited]**).
2. **Deterministic event keys** (`notify::event_key`): GitHub entity + stem > thread id > sender + stem. This is the same idea as a PagerDuty `dedup_key` ("events sent with the same dedup key are grouped into the same alert") and ntfy topics. It needs no AI, no network and no clock. Keep it exact. Do not add fuzzy hashing (§5).
3. **Count-up instead of silence** ("Sir, N more since you last heard"). The user keeps the information without the repeats. This is the user-facing form of PagerDuty's grouped-alert log.
4. **Escalation and Critical break through. A key is released when its alert was never heard.** This avoids the worst failure, muting something the owner never heard. Change 160 already fixed the "key marked heard before it spoke" bug.
5. **Gate before wording** (`key_in_cooldown` before `plain_alert_text`). A suppressed repeat never pays for a cloud call, and the cloud rewrite is **default OFF**. This meets the zero-credit owner path.
6. **Urgency tiers bound in time**: Medium expires after 15 min active, High after 10 min active or 30 min in a meeting, and Critical waits politely for at most 8 s. "Active" time excludes meeting, focus and snooze, so an alert held through a meeting is still fresh afterwards. The research basis is right: interrupt at breakpoints. Iqbal & Bailey (CHI 2008) found breakpoint-scheduled notifications reduced frustration and reaction time compared with immediate delivery, and Attelia (Okoshi et al., PerCom 2015) reports 46 % lower NASA-TLX load in the lab and 33 % in a 16-day, 30-person field study for timing-sensitive users **[cited]**.
7. **Speech and toast are separate channels.** `notify_hub::publish_*` raises the visual toast as soon as a poll finds something. Speech may be deferred. The first feedback is visual and immediate, so **only the poll interval delays the first signal the user sees**.
8. **notify_brain's failed / still-failing / fixed state machine** (`STILL_FAILING_MS = 6 h`, `FAIL_FORGET_MS = 12 h`). This is Alertmanager's `repeat_interval` (default 4 h) and resolved-notification idea **[cited]**, applied per entity. Keep it.
9. **Quiet first contact** (mailwatch baseline, WhatsApp first sight learns history silently). This prevents a burst of old items on connect.

### Genuine gaps (ordered by user impact)

1. **Detection latency is set by the poll loops, not by the policy.** Section 3 has the arithmetic. Gmail averages about 46 s from mailbox to toast while the user is active. For a user who is present but has not touched the mouse for 5–20 minutes (reading, on a call), it is about 4 minutes on average and up to about 8.5 minutes, because mailwatch's "idle" threshold (300 s, `user_idle_secs() < 300`) is far shorter than the policy's "away" threshold (`AWAY_AFTER_SECS = 1200`). WhatsApp's 45 s cadence on a 30 s tick behaves as 60 s.
2. **The shared hourly cap can turn High alerts into silent cards** (correction table above).
3. **Windows DND, Focus and presentation mode are ignored for speech**, although the toast path honours some of them.
4. **The Medium window can roll forever** in a sustained storm (testing doc §9). A key repeating more often than every 5 minutes stays silent for the whole storm.
5. **Mass release after a hold.** After a meeting or focus period, held alerts leave one per tick with a 20 s gap, which eats the hourly budget, instead of becoming one grouped line.
6. **Sentinel vs mailwatch double announcements** (no event key on Sentinel).
7. **No decision log or trace.** There is no per-alert record of `t_detect → t_submit → verdict → t_speak` on device, so Phase C tuning and live proof have no data source.
8. **Interruptibility uses only NEXUS idle**, not OS input or task switches, which are the cheapest breakpoint proxies a desktop has.
9. `seen` is unbounded, `read_cfg` re-reads `settings.json` from disk on every submit and on every tick while anything is pending, and `TICK_SECS = 30` in the poll loops quantises every cadence.

### Over-engineering risk (do not build yet)

- **Learned interruptibility models or contextual bandits.** Duolingo's recovering-bandit work (Yancey & Settles, KDD 2020) optimises "millions of daily reminders" **[cited]**. One user produces a few alerts per hour, which is orders of magnitude too little data for a bandit to beat fixed rules. PrefMiner's lesson is better suited here: mine simple **rules** and have the user accept or discard them (Mehrotra et al., UbiComp 2016) **[cited]**. NEXUS already has this "suggest, user confirms" shape in `habits.rs`.
- **SimHash/MinHash near-duplicate subjects.** The exact stem key already merges the repeat shapes seen in the data (CI runs, `Re:` chains, counters). Fuzzy matching adds false merges, which here mean silent drops, and these are worse than a duplicate line.
- **IPS / counterfactual off-policy evaluation.** It needs logged randomised exploration (Li et al., "Unbiased offline evaluation of contextual-bandit-based news article recommendation", WSDM 2011 **[cited]**). For a deterministic policy, replaying recorded signal traces through a modified engine is exact for the policy's own decisions (it cannot predict how the user would have reacted). That simpler replay is enough (R11).

---

## 2. Ranked recommendations

Each item gives the idea, evidence, a design at module/function level, the expected effect with its basis, RAM, dependency and licence impact, risk, effort, and how to measure it.

### R1. Make detection cadence near-free and decouple it from the 30 s tick (largest latency win)

- **Evidence.**
  - Gmail quota: 6,000 quota units per user per minute; `history.list` = 2 units; `messages.get` with `format=metadata` = 20 units, and 60 for `full` **[cited, Gmail API quota page]**.
  - GitHub: "Making a conditional request does not count against your primary rate limit if a 304 response is returned" **[cited, GitHub REST best practices]**. `github_watch` already sends `If-None-Match` for each repo's runs, but not for the `/user/repos` list it fetches on every poll.
  - The WhatsApp bridge is on localhost (`127.0.0.1:8765`), so polling it costs no external quota.
- **Design.**
  1. `mailwatch::start`: replace the fixed `sleep(TICK_SECS = 30)` and the `next_due` check with a sleep **until the earliest due account** (`tokio::time::sleep_until(min(next_due))`). Do the same in `wa::start` and `github_watch::start`. This removes the rounding, so 45 s really means 45 s.
  2. New cadences while the user is present: Gmail `ACTIVE_POLL_SECS 90 → 20`; WhatsApp `45 → 15`; GitHub `120 → 60`, plus an ETag on `/user/repos` so most polls are free 304s.
  3. **Use the policy's own presence definition** for the "active" decision: `proactive_policy::someone_is_here()` (OS idle < 20 min and not locked) instead of `user_idle_secs() < 300`. Keep `IDLE_POLL_SECS` only for "nobody at the PC", when speech is impossible anyway and only the card/briefing needs the mail.
  4. Keep the existing error backoffs (Auth 30 min, RateLimited 10–15 min, exponential `Other`).
  5. **Later option, only for users with their own OAuth client** (the "custom developer credentials" drawer exists): Gmail `users.watch` plus a Pub/Sub **pull** subscription. No public endpoint is needed, `watch` must be renewed at least every 7 days (daily is recommended), and notifications are capped at 1 per second per user **[cited]**. It needs a GCP project, a topic, and `gmail-api-push@system.gserviceaccount.com` publish rights. Keep polling as the fallback. Effort L. Do not make it the default (onboarding burden, and NEXUS must not host a shared topic: §0 "no NEXUS-hosted").
- **Expected effect (arithmetic over [code] constants; real loop body time `d` added).** Mean wait from mailbox to detection is half the period.

  | Source | Today: period / mean wait / worst | After: period / mean wait / worst |
  |---|---|---|
  | Gmail, user active | ≈ 90 s + d / ≈ 46 s / ≈ 95 s | 20 s / ≈ 10 s / ≈ 21 s |
  | Gmail, present but OS-idle 5–20 min | 480 s + d / ≈ 4 min / ≈ 8.5 min | 20 s / ≈ 10 s / ≈ 21 s |
  | WhatsApp | ≈ 60 s + d (45 s rounded up by the 30 s tick) / ≈ 31 s / ≈ 62 s | 15 s / ≈ 8 s / ≈ 16 s |
  | GitHub | ≈ 120 s + d / ≈ 61 s / ≈ 122 s | 60 s / ≈ 30 s / ≈ 61 s |

  Gmail cost after the change is 3 × 2 = 6 units/min for `history.list` (0.1 % of the per-user quota) plus 20 units per new mail. Gmail's own delivery delay into the mailbox is outside our control and unmeasured.
- **RAM / deps / licence**: none.
- **Risk**: more wake-ups (about 3 small HTTPS GETs a minute **[estimate: negligible CPU]**). A 429 still backs off. The 20 s value is a hypothesis to confirm with the decision log.
- **Effort**: S.
- **Measure**: add `t_detect` (poll found the id) and the Gmail `internalDate` to the decision log (R11). Report p50/p95 of `t_detect − internalDate` over a day, before and after. Unit-test `next_delay_secs` with the new presence input.

### R2. Parallelise per-poll fetches

- **Evidence.** `mailwatch::fetch_metas` and `attach_bodies` await each `messages.get` **sequentially** (up to 40 metadata fetches and 5 `format=full` fetches per poll) **[code]**. `github_watch::poll_once` walks up to 10 repos sequentially **[code]**.
- **Design.**
  - `futures::stream::iter(ids).map(|id| gmail_meta(..)).buffer_unordered(4)`, with order restored by index. The same pattern applies to bodies and GitHub repos.
  - Concurrency 4 keeps within the per-user rate limit: 40 × 20 units = 800 units per burst, under 6,000 per minute.
  - Keep `MAX_*_PER_POLL`.
- **Expected effect [estimate]**: for N new mails, poll time falls from about N × RTT to about ⌈N/4⌉ × RTT. With an assumed (unmeasured) RTT of 150–300 ms, a 3-mail poll goes from about 0.5–0.9 s to about 0.15–0.3 s. Small next to R1, but it is on the critical path for every alert.
- **RAM / deps**: none (`futures` is already a dependency of tokio users; confirm in `Cargo.toml`).
- **Risk**: a 429 under bursts. Treat a 429 as `RateLimited`, as today.
- **Effort**: S.
- **Measure**: log poll duration per account (`poll_ms`) in the decision log, then compare p95.

### R3. Respect the OS "do not disturb" states in the speech gate

- **Evidence.** `SHQueryUserNotificationState` documents `QUNS_BUSY` (2: full-screen app or presentation settings), `QUNS_RUNNING_D3D_FULL_SCREEN` (3) and `QUNS_PRESENTATION_MODE` (4) **[cited, Microsoft Learn]**. NEXUS already calls it, but only for the toast (`notify_toast::shell_blocks_banner`). Windows 11 exposes `Windows.UI.Shell.FocusSessionManager.IsFocusActive` plus an `IsFocusActiveChanged` event. Only Start and Deactivate are Limited-Access; reading is not marked LAF **[cited]**.
- **Design.**
  - Add `os_dnd: bool` to `Signals`, filled in `collect_signals` from a cached value refreshed at most every 2 s: QUNS ∈ {2,3,4}, or `IsFocusActive` where `IsSupported`.
  - In `evaluate`, treat `os_dnd` like `focus`: hold Medium, and let High wait until its existing ceiling.
  - Critical keeps its meeting-style override only if a new setting `proactiveCriticalInDnd` (default **true**, mirroring `proactiveCriticalInMeeting`) allows it.
  - Fix the misleading comment about QUNS 6.
- **Expected effect**: quality. No line spoken over a full-screen presentation or game, or during Windows Focus. Latency is unchanged when DND is off.
- **RAM / deps**: none for QUNS. `FocusSessionManager` needs the `windows` crate `UI_Shell` feature (MIT/Apache).
- **Risk**: QUNS 2 also fires for any borderless full-screen window, such as a full-screen browser video. That is arguably correct for Medium. Check the `IsSupported` behaviour on Windows 11 22H2 vs 23H2 live (not verified).
- **Effort**: S.
- **Measure**: extend `evaluate_is_total_over_signal_combinations` and add the new promise to the timeline replay ("no non-Critical line while `os_dnd`"). Add it to `scripts/mutations-proactive.json` and run a live checklist step (PowerPoint slideshow plus a Medium alert).

### R4. Breakpoint-aware Medium gate from OS input (quality, bounded latency)

- **Evidence.** Interruptions at breakpoints cost less, and coarse breakpoints between tasks cost least (Iqbal & Bailey 2008). Attelia detects breakpoints from UI events and app switches on the device itself **[cited]**. NEXUS already has `GetLastInputInfo` (`memcore::resume::user_idle_secs`, `last_input_tick`) and foreground-window helpers.
- **Design.**
  - Add `input_quiet_ms` (time since the last OS keyboard or mouse event) and `task_switch_recent` (foreground window changed within the last 3 s) to `Signals`.
  - New Medium rule: speak when not busy AND `nexus_idle ≥ 10 s` AND (`input_quiet_ms ≥ 4 s` OR `task_switch_recent`). After `MEDIUM_BREAKPOINT_PATIENCE = 120 s` of waiting, accept any `input_quiet_ms ≥ 1.5 s` gap. `MEDIUM_EXPIRE_MS` is unchanged.
  - This replaces the blunt "NEXUS idle 30 s". All values are **hypotheses**, to be tuned with R11 data.
- **Expected effect [estimate]**: fewer lines spoken while the user is mid-typing. Medium latency right after a NEXUS turn drops from at least 30 s to about 10 s. While the user types continuously, it rises by up to the patience time.
- **RAM / deps**: none. One extra `GetLastInputInfo` call per tick is microseconds.
- **Risk**: users who type continuously get later Medium lines. The patience cap bounds this.
- **Effort**: M (signal plumbing plus replay generator update).
- **Measure**: in the replay, add synthetic typing bursts and assert "no Medium spoken with `input_quiet_ms` < 1.5 s". Live: count "spoken while keyboard active in the last 1 s" from the decision log.

### R5. Event-driven ticker plus cached config

- **Evidence.** The ticker sleeps a fixed 2 s **[code]**. A High alert waiting for "NEXUS finished speaking" or "user stopped speaking" is released up to 2 s late, about 1 s on average **[arithmetic]**. `read_cfg` reads and parses `settings.json` from disk on every submit and every tick while anything is pending **[code]**.
- **Design.**
  - A `static WAKE: tokio::sync::Notify`. Call `proactive_policy::poke()` from TTS end (the `orchestrator_done` handler), capture end, meeting end, focus release, snooze expiry and the `IsFocusActiveChanged` event.
  - The ticker runs `select!{ WAKE.notified(), sleep(2 s) }`.
  - Cache `Config` in a `OnceLock<RwLock<(mtime, Config)>>` refreshed by `save_settings`.
- **Expected effect**: High/Critical released at the breakpoint itself instead of up to +2 s later (saves ≈1 s mean and ≤2 s worst **[arithmetic]**). No disk I/O in the steady state.
- **RAM / deps**: none.
- **Risk**: a lost wake-up only costs the old 2 s, because the fallback sleep stays.
- **Effort**: S.
- **Measure**: decision log `t_breakpoint → t_speak`. Unit test: a poke releases the alert without advancing time by a tick.

### R6. Pre-render the alert audio while it waits (or during the heads-up beat)

- **Evidence.** The brief gives uncached cloud TTS as about 1.5–2 s to first audio (brief §1, **not verified by me**). The disk cache only stores short lines with **no digits, `@` or `/`** (`tts_cache_disk::cacheable`) **[code]**, so most alert lines (repo names, counts) never hit it. The alert's final text, including the count-up stamp, is fixed at `submit` (`gate_event_key` runs before queueing) **[code]**. Every non-boot line also waits a 300 ms heads-up beat (`HEADS_UP_MS`) **[code]**.
- **Design.**
  - `tts::prerender(id, text, voice) -> ()`. It synthesises into a 4-entry in-memory LRU keyed by `(voice, text)`, with no disk write, so private content is not persisted.
  - Call it from `proactive_policy::execute` for any `Speak`, *concurrently with* the heads-up sleep.
  - For Medium/High alerts that are queued (`Verdict::Wait`), call it from `submit` when the expected wait exceeds about 2 s, and drop it on `Card` or expiry.
  - `speak_text` checks the LRU first.
  - Respect `focus_mode` and local-STT-only privacy settings. Piper (local) is the fallback when there is no network, as today.
- **Expected effect [estimate, based on the brief's unverified TTS figure]**: queued alerts start with no synthesis wait (saves the whole ≈1.5–2 s). Immediate alerts hide 300 ms of synthesis behind the beat.
- **RAM**: about 1–4 MB for 4 entries (a 6 s line at 24 kHz f32 ≈ 0.6 MB) **[estimate]**. Within budget.
- **Risk**: wasted synthesis for alerts that later become cards, which matters only if edge-tts has quotas (it is free and unauthenticated today). The voice could change between render and play; key by voice to avoid that.
- **Effort**: M.
- **Measure**: `t_speak_cmd → first_audio_ms` in the decision log, comparing prerender hit and miss.

### R7. Cap the rolling Medium window (fix long-storm silence)

- **Evidence.** PagerDuty content-based grouping: the window "extends each time an alert is grouped, up to 24 hours" **[cited]**. A rolling window is fine, but it is **capped**. Alertmanager re-notifies an ongoing group every `repeat_interval` (default 4 h) **[cited]**. NEXUS's own notify_brain re-mentions a continuing failure after 6 h.
- **Design.**
  - Add `first_suppressed_ms` to `KeyNote`.
  - In `would_suppress`, return `false` when `dropped > 0 && now − first_suppressed_ms ≥ MEDIUM_KEY_MAX_SILENCE_MS` (hypothesis **30 min**; tune with R11). The next line then carries the existing count-up ("Sir, 12 more since you last heard — …") and resets the window.
  - Add the replay property: no key with `dropped > 0` stays unheard longer than the cap plus one gap.
- **Expected effect**: a storm costs at most 2 lines per hour per key (with the cap at 30 min) instead of 0. The existing 6/hour cap still bounds the total.
- **RAM / deps**: one `u64` per key.
- **Risk**: newsletter storms get one extra line every 30 min. The user can mute the key (R12).
- **Effort**: S.
- **Measure**: new unit timeline (a repeat every 2 min for 2 h → exactly ⌈120/30⌉ lines), the replay property, and a mutation that removes the cap.

### R8. Per-tier budgets: Medium must not spend High's voice

- **Evidence.** The hourly cap is shared, and when it is exceeded the alert is carded (`rate_limited`) **[code]**. A token bucket (RFC 2697, single-rate three-colour marker, is the canonical spec of committed rate plus burst **[cited]**) gives each class its own rate and burst.
- **Design.** Replace `spoken: Vec<u64>` + `MAX_PER_HOUR` with two sliding-window budgets: `MEDIUM_PER_HOUR = 4`, and `NONCRIT_PER_HOUR = 6` total (so High always has at least 2 slots). An over-budget Medium waits for its expiry instead of being carded immediately (it may still speak in the same hour once budget frees). An over-budget High becomes a card only if it also exceeds the total. Critical stays unlimited. The 20 s gap is unchanged.
- **Expected effect**: High alerts are never silenced by Medium chatter. Unit-test it.
- **RAM / deps**: none.
- **Risk**: changes the user-visible "at most 6/hour" promise only in how it is split. Document it.
- **Effort**: S.
- **Measure**: replay assertion "a High is never `rate_limited` while fewer than 2 Highs were spoken in the last hour". Update `hourly_cap_*` and the mutation spec.

### R9. Release digest: one grouped line after a hold

- **Evidence.**
  - Fitz et al. (2019, *Computers in Human Behavior* 101, randomised field study, 237 participants): batching notifications three times a day improved attention, productivity, mood and sense of control. Hourly batching showed few benefits, and no notifications raised anxiety and fear of missing out **[cited]**.
  - Alertmanager `group_wait` (default 30 s) and `group_interval` (default 5 min) collect a group before notifying **[cited]**.
  - Novu's digest offers "when events repeat" batching **[cited]**.
- **Design.**
  - In `Engine::run`, when a release moment occurs (the previous tick was blocked by meeting, focus, snooze or `os_dnd` and now is not) and **two or more** Medium alerts are pending, emit **one** `Speak` built by a pure `digest_text(&[Alert])`. Example: "Sir, while you were busy: 3 emails — 2 GitHub, 1 exam notice." It is built from the categories via `mailtriage` labels, with no AI. All covered ids are marked spoken and linked.
  - High alerts are still spoken individually (most urgent first).
  - The digest counts as one line against the budgets.
- **Expected effect**: after a 30-minute meeting with 4 held Medium alerts, today's ≥4 lines over ≥60 s (20 s gaps) and 4 budget units become 1 line and 1 unit **[arithmetic]**.
- **RAM / deps**: none.
- **Risk**: digest wording must stay ≤15 words (reuse the Phase D word-budget discipline).
- **Effort**: M.
- **Measure**: a replay property (at most one Medium line within 20 s after any release) and a unit test on `digest_text`.

### R10. Cross-source dedupe (Sentinel vs mailwatch) by message id and event key

- **Evidence.** Alertmanager inhibition mutes target alerts while a matching source alert exists **[cited]**. Testing doc §9 confirms the overlap is unresolved.
- **Design.**
  - Sentinel submits with `notify::event_key("mail", thread_id, sender, subject)`, so the 2-minute High guard applies against the same thread key mailwatch uses.
  - Add `proactive_policy::told_message(msg_id)`, a 256-entry ring filled by `on_spoken` for `mail_<id>` ids. When Sentinel would announce the same Gmail message id that mailwatch already spoke, submit it as a card (`already_told`).
  - An explicit watch-specific *deadline change* stays High and is not suppressed, because the text differs and the user requested it.
- **Expected effect**: no double announcement of one email. No latency change.
- **RAM**: about 256 × 32 bytes.
- **Effort**: S.
- **Measure**: a fixture test with one message seen by both pipelines (one Speak, one Card).

### R11. Decision log plus recorded-fixture replay (Phase F done properly)

- **Evidence.** Phase C cannot be tuned without data (testing doc §8). For a deterministic policy, re-running recorded inputs through a modified engine gives that policy's exact decisions. Bandit-style IPS (Li et al. 2011) is only needed for stochastic logging policies **[cited]**.
- **Design.**
  1. `proactive_policy::trace(record)` appends a JSONL row to `%APPDATA%/…/proactive_trace.jsonl` (rotated at 2 MB, **no alert text**, only a salted hash of `id`, the event key, urgency, source, a `Signals` snapshot, the verdict and reason, and `t_detect / t_submit / t_decide / t_speak_cmd / first_audio_ms`). Gate it behind `proactiveTrace` (default on, local only).
  2. `src-tauri/tests/proactive_replay.rs` loads fixtures under `tests/fixtures/notify/*.jsonl`. These are synthetic but shaped like real mail, WhatsApp and GitHub sequences, plus signal traces. It drives `mailtriage::classify → notify::event_key → Engine` and asserts the spoken transcript, which automates the testing doc §7 BOT test.
  3. `nexus notify replay <trace.jsonl> --set MEDIUM_KEY_COOLDOWN_MS=…` re-runs a recorded day under new constants and prints spoken/carded/latency deltas. This is the Phase C tool.
- **Expected effect**: turns every threshold from a hypothesis into a tuned value, and gives a live-proof line.
- **RAM**: none at rest. Disk ≤ 2 MB.
- **Risk**: privacy. Keep the log hash-only, with no sender or subject (§4).
- **Effort**: M.
- **Measure**: the harness itself, plus a CI job.

### R12. Deterministic feedback: "stop telling me about this" per key, and confirmable rules

- **Evidence.** PrefMiner: interpretable rules mined from behaviour, which users accept or discard at run time instead of a black box (Mehrotra et al., UbiComp 2016) **[cited]**. NEXUS already has the mail sender mute and `habits.rs` suggestion confirmation.
- **Design.**
  - Generalise `mute_sender` into `notify_mute(event_key_prefix, ttl)` (for example `mail:gh:owner/repo:`, `wa:<jid>`, `nb:github:zync:`), set by voice ("stop telling me about this", applied to the last spoken alert's key, as `last_alert_sender` does today) or by a card's dismiss button. It is checked in `Engine::submit` before the key gate: a muted key becomes a card with reason `user_muted`.
  - Count card dismissals per key prefix in `habits.rs`. After 3 dismissals with 0 opens, *suggest* a mute and let the user confirm. Nothing is ever auto-muted.
- **Expected effect**: quality, and fewer repeated unwanted lines.
- **RAM / deps**: none (store facts).
- **Risk**: over-muting. Mutes have a TTL (default 7 days) and are listed in the Memory tab or Hub.
- **Effort**: M.
- **Measure**: unit tests, plus decision-log reason counts.

---

## 3. Latency budget: event → speech (one notification)

Where the time accrues today, for a Medium Gmail alert to a user who is present and not talking to NEXUS:

| Stage | Today | Basis | Target | Bought by |
|---|---|---|---|---|
| Mail lands → poll notices | mean ≈ 46 s, worst ≈ 95 s (active); mean ≈ 4 min, worst ≈ 8.5 min (present, OS-idle 5–20 min) | **[code]** `ACTIVE_POLL_SECS 90`, `IDLE_POLL_SECS 480`, `TICK_SECS 30`, idle test `< 300 s` | mean ≈ 10 s, p95 ≤ 20 s | R1 |
| Poll work (history + N metadata + ≤5 bodies, sequential) | ≈ (N + bodies) × RTT, unmeasured | **[code]** sequential awaits; RTT **[estimate]** | ≤ 0.5 s p95 | R2 |
| Wording | μs (local template); ≤ 4 s if the cloud rewrite is on (default OFF) | **[code]** `tokio::time::timeout(4 s)` | μs | keep default OFF |
| Toast (first visible feedback) | right after the poll | **[code]** `notify_hub::publish_gmail` | unchanged | (R1 moves it earlier) |
| Policy gate | 0 s when free; else NEXUS-idle ≥ 30 s, gap ≥ 20 s, tick ≤ 2 s | **[code]** | NEXUS-idle ≥ 10 s plus OS breakpoint; release ≤ 50 ms after a breakpoint | R4, R5 |
| Heads-up beat | 300 ms | **[code]** `HEADS_UP_MS` | 300 ms (keep; it is a UX ritual) | R6 hides synthesis inside it |
| TTS to first audio | ≈ 1.5–2 s uncached edge-tts | brief figure, **unverified** | ≤ 0.3 s on a prerender hit | R6 |
| **Typical total (user active, gate free)** | **≈ 48 s mean** | sum of the rows above | **≈ 11 s mean** | R1 + R2 + R5 + R6 |

Per-source detection after R1: WhatsApp ≈ 60 s → 15 s period, GitHub ≈ 120 s → 60 s (CI outcomes tolerate it). Sentinel watched threads stay at 15 s.

Repo-measured context: in the synthetic timeline replay, the policy's own wait is Critical p95 8 s, High p50 0 s and Medium p50 20 s (p95 15.5 min, which is meeting time) **[repo-measured]**. Once R1 lands, the policy, not the poll, becomes the main source of delay for Medium, and that delay is deliberate.

---

## 4. Production-readiness checklist

**Observability (on-device, cheap)**
- [ ] JSONL decision log (R11), hash-only, rotated at 2 MB, plus counters exposed through the existing health/diagnostics IPC: alerts by tier and source, spoken/carded by reason (`stale`, `rate_limited`, `event_key_cooldown`, `nobody at the PC`, `user_muted`, `already_told`), p50/p95 of `t_detect − internalDate`, `t_submit → t_speak_cmd` and `first_audio_ms`.
- [ ] Per-source poll health: last success, consecutive failures, current cadence, last 429. Add a `nexus check` row ("Mail watch: OK, 20 s, last poll 7 s ago").
- [ ] A one-line console `[PROACTIVE]` record per decision (already partly present as `tracing::info!`). Keep it as the live-proof evidence.

**Failure modes and fallbacks**
- [ ] Gmail `NotFound` history id → re-baseline quietly (exists). Auth → one spoken sign-in line per day (exists). 429 → 10 min backoff (exists). Keep these with R1.
- [ ] GitHub `x-ratelimit-remaining ≤ 50` → 15 min (exists). Add an ETag on the repo list (R1).
- [ ] WhatsApp bridge down → 5 min (exists).
- [ ] TTS failure → the card remains, and do not re-speak. Prerender miss → normal path.
- [ ] Engine mutex poisoning: `ENGINE.lock()` returning `Err` currently drops submits silently (`let Ok(mut g) = … else { return }`). Recover with `into_inner()` as `mailwatch` does for `LAST_ALERT`.
- [ ] Bound `Engine.seen` (LRU of 2,000 ids, or keep ids only until the alert ends plus 1 h). Add a property test: re-submitting an id after its alert ended and its TTL passed is accepted. Keep the WhatsApp unique-id convention.

**Rate limits**
- [ ] Tiered budgets (R8), storm cap (R7), digest (R9). The per-user Gmail and GitHub quotas are documented above. Each source keeps its own backoff.

**Privacy**
- [ ] Bodies stay in memory only (exists: `MailMeta` `Debug` hides them). The decision log has no text, sender or subject. The prerender cache stays in memory, not on disk. The cloud rewrite stays default OFF and behind name redaction (exists).

**Config and kill switches**
- [ ] Existing: `memcoreMail`, `memcoreGithubWatch`, `memcoreWhatsapp` (default off), `memcoreMailPlain` (default off), `proactiveCriticalInMeeting`, snooze.
- [ ] New: `proactiveCriticalInDnd` (R3), `proactiveTrace` (R11), `mailPollSecs` / `waPollSecs` clamped to [15, 600] (R1), `proactiveDigest` (R9), and a global `proactiveSpeech` master switch (cards only).

**Test plan**
- [ ] Extend `timeline_tests` with the new promises: no non-Critical line under `os_dnd`; no key unheard past the storm cap; High never `rate_limited` while under its reserve; at most one Medium line within 20 s after a release (digest); no Medium spoken with `input_quiet_ms < 1.5 s`.
- [ ] Add each promise as a mutation to `scripts/mutations-proactive.json` (keep 100 % killed).
- [ ] Recorded-fixture replay (R11) in CI: CI storm, `Re:` chain, mixed batch, WhatsApp 3-in-5-min, a Sentinel and mailwatch double, and a 30-minute meeting hold → one digest.
- [ ] A property test for `notify::stem` idempotence (`stem(stem(x)) == stem(x)`) and for key-prefix stability under `Re:`/counter noise. There is no proptest dependency; the LCG style used in `timeline_tests` is enough.
- [ ] Mock-server tests for the parallel fetch (R2), covering order restored and 429 → `RateLimited`.

**Rollout stages and exit criteria**
1. **Stage 0 (trace only)**: ship R11 logging plus R5 and R2 (behaviour-neutral). Exit: 3 owner days of trace and no regression in the replay or mutation suite.
2. **Stage 1 (latency)**: R1 cadences plus R6 prerender. Exit: measured Gmail p95 `t_detect − internalDate` ≤ 25 s and `first_audio_ms` p50 ≤ 400 ms on a prerender hit, with no 429 in 3 days.
3. **Stage 2 (policy quality)**: R3, R7, R8, R10. Exit: the testing doc §7 BOT, OWNER and High-bypass checks pass live and are recorded under `docs/testing/runs/`.
4. **Stage 3 (UX)**: R4, R9, R12. Exit: owner soak with "spoken while typing" ≤ 1/day and no reported missed High.
5. Only after stage 3, retune constants with `nexus notify replay` (Phase C) and commit each change together with its updated timeline test.

---

## 5. Do-not-do list

| Tempting idea | Why not |
|---|---|
| NEXUS-hosted Gmail Pub/Sub topic or webhook relay (Cloudflare) for everyone | It is NEXUS-hosted infrastructure handling the user's mail notifications (§0 privacy, BYOK). It is allowed only with the user's own GCP project (R1, later option). |
| IMAP IDLE as a push substitute | IMAP needs the full-mail OAuth scope rather than `gmail.readonly`. **I did not verify the exact scope or Google's verification class from a primary source** (the Gmail IMAP page confirms XOAUTH2 but names no scope). It also needs a persistent socket per account. Re-check before considering it. |
| A learned interruptibility model, contextual bandit or RL timing policy | Too little single-user data (Duolingo-scale methods target millions of sends). It adds RAM and an ML dependency to a path that must stay deterministic. Use the rules and confirmations from R12 instead. |
| An LLM to decide urgency, dedupe or wording by default | It breaks the zero-AI-credit owner path, and Apple paused its AI news summaries in Jan 2025 after hallucinated headlines (already recorded in the testing doc §4). Keep the cloud rewrite optional and off. |
| SimHash/MinHash or embedding near-duplicate merging | A false merge here is a silently dropped alert. The exact stem keys cover the observed repeat shapes. |
| Extending the Medium cooldown to High or Critical, or dropping Critical in DND without an opt-out | Break-through is a design property (testing doc §8). Use guards and opt-outs, never silence. |
| Polling faster than about 15 s, or polling while nobody is at the PC | Speech is impossible when nobody is there (`someone_is_here`). Polling faster than about 15 s gives diminishing returns against Gmail's own delivery delay. Keep the backoffs. |
| Removing the 300 ms heads-up beat to "save latency" | It is the access ritual from the CUI 2021 interruption study cited in the code. Hide work inside it (R6) instead. |
| Auto-muting keys from dismissals | A user who dismisses an alert may still want it. Suggest the mute and require confirmation (R12). |

---

## 6. Open questions / not verified

1. **Real TTS first-audio latency** for edge-tts and Piper on the target laptops. The brief's 1.5–2 s figure is unverified and decides R6's value. Measure it with `first_audio_ms`.
2. **Gmail delivery delay** (send → `history.list` visibility) is unknown. If it is often more than 20 s, R1's 20 s cadence is already at the point of diminishing returns.
3. Effective per-call RTT to `gmail.googleapis.com` and `api.github.com` from users' networks (sets R2's real gain).
4. Whether Windows 11 Do Not Disturb (not Focus) changes `SHQueryUserNotificationState`, and whether `FocusSessionManager.IsSupported` is true on 22H2/23H2 retail builds. These need a live check on Windows.
5. Whether `MEDIUM_KEY_COOLDOWN_MS` (5 min), the High guard (2 min), the storm cap (30 min) and the R4 breakpoint values are right. All are hypotheses until R11 trace data exists. The repo's replay timelines are synthetic, as their run doc itself states.
6. Whether the whatsapp bridge exposes a push or event stream. If it does, an event subscription would replace the 15 s local poll entirely. I did not inspect the bridge.
7. Nothing in the app produces a **Critical** alert yet (run doc 2026-11-22), so Critical-path latency and the meeting override have never run live.
8. Exact Gmail API quota-unit costs changed historically (the current page lists 20 units for metadata `messages.get`; older material says 5). The page as fetched on 2026-11-28 is what this report uses.

---

## Sources

- Gmail API usage limits and quota units: https://developers.google.com/workspace/gmail/api/reference/quota
- Gmail push notifications (pull subscription, 7-day `watch`, 1 event/s): https://developers.google.com/workspace/gmail/api/guides/push
- Gmail IMAP/SMTP (XOAUTH2): https://developers.google.com/workspace/gmail/imap/imap-smtp
- GitHub REST best practices (conditional requests, polling vs webhooks): https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api
- Prometheus Alertmanager configuration (`group_wait`, `group_interval`, `repeat_interval`, inhibition): https://prometheus.io/docs/alerting/latest/configuration/
- PagerDuty content-based alert grouping (rolling window capped at 24 h): https://docs.pagerduty.com/ai-automation/aiops/noise-reduction/alert-grouping/content-based-alert-grouping
- PagerDuty event management / dedup_key: https://support.pagerduty.com/docs/event-management
- Novu digest step: https://docs.novu.co/platform/workflow/add-and-configure-steps/configure-action-steps/digest
- Microsoft Learn, QUERY_USER_NOTIFICATION_STATE: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state
- Microsoft Learn, FocusSessionManager: https://learn.microsoft.com/en-us/uwp/api/windows.ui.shell.focussessionmanager
- Iqbal & Bailey, "Effects of intelligent notification management on users and their tasks", CHI 2008 (DOI 10.1145/1357054.1357070): https://researchr.org/publication/IqbalB08 ; technical report https://www.ideals.illinois.edu/items/11417
- Okoshi et al., "Attelia: Reducing user's cognitive load due to interruptive notifications on smart phones", PerCom 2015: https://julian-ramos.github.io/papers/Okoshi2015.pdf ; https://dblp1.uni-trier.de/rec/html/conf/percom/OkoshiRNNDT15
- Mehrotra, Hendley, Musolesi, "PrefMiner", UbiComp 2016: https://research.birmingham.ac.uk/en/publications/prefminer-mining-users-preferences-for-intelligent-mobile-notific
- Pielot, Church, de Oliveira, "An in-situ study of mobile phone notifications", MobileHCI 2014: https://ic.unicamp.br/~oliveira/doc/MHCI2014_An-in-situ-study-of-mobile-phone-notifications.pdf
- Fitz et al., "Batching smartphone notifications can improve well-being", Computers in Human Behavior 101 (2019): https://scholars.duke.edu/display/pub1402953 ; https://communities.springernature.com/posts/batching-notifications-can-improve-attention-well-being-and-productivity
- Yancey & Settles, "A Sleeping, Recovering Bandit Algorithm for Optimizing Recurring Notifications", KDD 2020: https://research.Duolingo.com/papers/yancey.kdd20.pdf
- Intelligent Notification Systems survey (Mehrotra & Musolesi): https://arxiv.org/pdf/1711.10171
- Li, Chu, Langford, Wang, "Unbiased offline evaluation of contextual-bandit-based news article recommendation algorithms", WSDM 2011: https://arxiv.org/abs/1003.5956
- RFC 2697, A Single Rate Three Color Marker (token bucket): https://www.rfc-editor.org/rfc/rfc2697
- Alarm fatigue context (Sendelbach & Funk 2013, AACN Adv Crit Care 24(4)): https://www.ncbi.nlm.nih.gov/books/NBK555522/ (the often-quoted "72–99 % false" range could not be confirmed in the article itself; not used for any number above)
- Eliciting Spoken Interruptions to Inform Proactive Speech Agent Design, CUI 2021 (as cited in `proactive_policy.rs`): https://arxiv.org/abs/2106.02077
