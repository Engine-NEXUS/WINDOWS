# 207 — PR 87 merged into this branch: hold Ctrl+Space types, "type for me" streams (2026-11-28)

Owner decision: bring in PR 87 (`feat/voice-typing-one-key`, "One key, one name") instead of fixing only this branch's dictation. The branch was merged whole (`origin/feat/voice-typing-one-key` into `feat/orb-dodge`), not cherry-picked: PR 87 was built on main after PRs #83-#86, and its hold-key commit depends on #85's live-caption code, so its 5 own commits cannot apply alone. That also brings in #83 (window theming, proactive policy, screen tour), #84 (Agent Island), #85 (live captions, Kiro, battery guard) and #86 (Maps, reverse engineer), which are already in main.

## What PR 87 gives (see its own change record 213 and `typing.rs`)
* Hold Ctrl+Space (400 ms or more): if the cursor is in a text box the words are typed there, else it is a command; a tap stays a command.
* "Nexus, type for me": hands-free typing with its own native microphone loop (`typing.rs`): the mic reopens after NEXUS's announcement, "done" ends it, "Nexus, send" sends (a bare "send" never does), a window change or a missing text box ends or pauses it with a specific line ("I can't see a text box, sir. Click where you want the text."), 30 s of silence ends it.

## Conflicts (3 files, 5 hunks) and how they were settled
* `commands.rs`: both sides added a default-value function; both kept (`default_agent_notices`, `default_battery_guard_*`).
* `intent_parser.rs`: PR 87's `bare_dictation_phrase` is used for the dictation phrases (it already strips "can you", "please", full stops); my extra phrases ("type everything I say", "type whatever I speak", "type what I speak") are kept; its doc comment kept.
* `orchestrator.rs`: both sides had changed the "Typing, sir" line; PR 87's wording ("Say done when you have finished") kept.

## One real overlap fixed
My frontend code reopened the mic for any typing session (`typing_mode_active`, `finishSpokenResult`, the recorder's silent-capture branch). PR 87's stream runs its own mic loop in Rust, so both would have opened captures at once and fought for the microphone. `typing_mode_active` now means only "the Ghostwriter room is open and the hands-free stream is not running": dictation belongs to PR 87's loop, the Ghostwriter room keeps my mic reopening and my "done / silence closes it and keeps the draft" rules.

## Verified
Merged tree: Rust library suite 3,702 pass, 2 flaky tests (below); frontend 1,381 pass, tsc clean; hygiene, IPC (274 commands), turn-end, window-opacity and dead-code ratchet (137 known, none new) pass.
Flaky and not from this work: `webhook::agent_event_http_tests::a_click_on_the_bar_still_reaches_the_agent_through_the_same_door` (passes alone; shares global state) and `stt_groq::tests::the_interim_request_goes_to_the_large_model...` (PR #85's code; failed 2 of 3 runs alone).

## Still open (from the live log of 2026-11-28 and PR 87's own notes)
* PR 87 was "not yet tested with a voice" by its own title; it typed in Notepad once and logged "sent once, not confirmed in the field" in another app.
* The dictation function still turns every insertion failure into one generic line ("The target changed or typing failed"); the real reason (field not readable, focus moved, lookup timed out, keys failed) is not logged. Next step: log the real reason, app and control type (never the words) and say it.
* Not run live: everything above on the merged build.
