# 225 — A heartbeat for schedules, and a morning digest you set yourself (2026-12-02)

Plan: [210](../features/210-24x7-agent-execution-plan.md), phase P2. Decisions taken as recommended: the module is `heartbeat.rs` (the timetable reminders keep `memcore/scheduler.rs`), the digest is off until you add it, default weekdays at 9:00 with a card and one spoken line.

## What it does
* Command Hub, Memory, **Morning Digest**: a switch, a time and the days. Nothing runs until you turn it on.
* Once a minute one small task (`heartbeat::start`) looks at your schedules. At the set time, if it has not yet run that day, it **takes** that day, then shows the digest.
* The digest gathers today's calendar, builds and deploys that are failing (from the book the build watchers keep) and open mail you have not been told about. If there is nothing, it says nothing.
* It shows a card (**that counts as delivered**) and adds one spoken line through the normal alert policy (it waits for you to be idle, out of a meeting, and not speaking).
* It is shown only when someone is at the PC and no meeting is on. If you were away, it is shown at your next presence **the same day**, never on a later day.
* Mail it tells you about is marked told, so the boot briefing does not repeat it.

## Rules that are tested
| Rule | How it holds |
|---|---|
| One run per day | The day is written to disk **before** anything is shown (`schedule_claim`); the same day, an earlier date (clock set back) or a failed write takes nothing |
| Asleep at the time | It still runs once when the laptop wakes, up to four hours late; after that the day is skipped |
| Focus Mode | Nothing is taken or shown while it is on; the day is still there when it ends |
| Skipped or repeated clock hour | Runs once |
| Unknown kind in the store | Never runs, listed as off |
| No sending kind | The only kind shows and says a summary; a request for any other kind is refused |
| Only you set schedules | No code that handles mail, WhatsApp, Telegram, the local webhook, tool servers, flows or the command parser can reach the schedule functions (a test reads those sources) |
| Limits | At most 8 schedules, 1 to 40 characters of letters, digits, `-` and `_`, days 0 to 6, a time inside one day |
| Forget everything | Erases the schedules |

## Not changed
The 30 s timetable reminders, and the mail and WhatsApp watchers, keep their own faster timers: a reminder minute must not wait for a 60 s beat.

## Checks
* Rust, shipped features (one thread): 3887 passed, 0 failed, 49 ignored; `owner-laptop` library: 3874 passed. Frontend: 1397 tests passed, type check and build clean. All gates pass; IPC contract: 3 new commands, all used by the Memory page; dead-code ratchet: no new findings.
* New tests: 20 Rust (heartbeat 16, store 4) and 3 frontend.
* Each new rule broken on purpose: 24 breaks, 24 made a test fail.
* Build `af5bbe1542ae9ca5` (`--owner-laptop`), run from the test folder.

## Seen live (2026-12-02, test profile, quiet mode)
* With no schedules, `schedules_list` was empty; a digest was added for two minutes ahead through the app's own command.
* At 19:10:09 the log shows `taken` (0.8 s earlier) then the card opening (`sidebar: shown with content`), `shown for 2026-12-02`, and one spoken line through the alert policy: "Welcome back, sir. Failing right now: a pull request in zync and the build in macos and the build in windows." The failing items came from the real build book of the test profile.
* `schedules_list` then showed `lastDate` and `deliveredDate` as that day.
* The app was closed and started again: over the next three minutes (more than two beats) nothing was taken or shown again, and the stored state was unchanged.
* The Command Hub, Memory page showed the **Morning Digest** card: "On: every day at 7:10 PM...", time 19:10, all seven day buttons pressed.
* The test schedule was removed afterwards so it does not repeat daily.

## Not verified
* **Not tried live:** a laptop asleep past the set time; a meeting or Focus Mode at the set time; a digest that was taken while nobody was at the PC and shown later; changing the time or days in the card (only its display was read).
* The sound was off (quiet mode), so the spoken line is seen in the log only, not heard. The card was seen opening in the log, not looked at on screen.
* The calendar needs a Google account; the test profile has none, so the calendar part of the digest is only tested as text.
* A card that cannot open is tried three times, then given up for the day; this glue (`deliver`) has no test of its own, only its decision rule.
