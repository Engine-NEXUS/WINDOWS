# 214 — Ghostwriter keeps your words (2026-11-29)

Replaced the same day: the draft room described here was removed by change 215.

A read of the code found that Ghostwriter could delete a draft, run dictated sentences as commands, stop listening and lose a draft on send. No saved log showed it ever being used, so these were found by reading, not seen live.

## Fixed

| Problem | Fix |
|---|---|
| A sentence ending in "forget it", "discard" or "exit mode" deleted the draft | These count only as the whole utterance (`ghostwriter.rs`, `match_command`); "OK" or "Nexus" in front and "please" after are allowed |
| Dictated sentences ran as commands (reminders, music, directions, calendar), or got "I couldn't match that command" | The room claims each sentence early in `process_transcript_inner` (`ghostwriter_claims`), before routines, device questions, continuation, parsing and every command route. It stays behind the countdown cancel, Voice Lock and an answer to a question NEXUS asked. Left to the normal path: asking for the room again, a spoken stop in a live ghost session, a voice the owner gate rejects |
| With the sidebar open the mic did not reopen after a line | A written line says nothing; Rust sends `typing:listen` and the stage reopens the mic (`reopenTypingMic`) |
| "Send it" cleared the draft while approval was still pending | The draft leaves the page only after the send succeeded (`ghostwriter::sent`, called from the confirm and retry paths), and only if the page still holds that text. The confirmation card is no longer drawn over |
| "change friday to monday" missed "Friday" | Whole-word match ignoring case; the replacement keeps the capital. If nothing matches, the sentence is written |
| "this is for the meeting tomorrow" became the recipient | Only a short name changes the recipient (`is_recipient`) |
| "open ghost writer" did not open it; "start ghost writer" started Ghost Mode | The two words are joined, and the writer is parsed before the control modes |

## Behaviour changes
* While the room is open, no other voice command runs until "done" or "discard" (this was the documented design; several commands slipped past it).
* "Noted, sir" is gone: speaking kept the mic shut while the next sentence started.

## Verified
Rust library suite: 3712 passed, 0 failed, 40 ignored (one earlier run failed `focus_mode::tests::paused_mirror_matches` once; it passed three times alone and in the next full run, and its file is unchanged). Frontend: 1386 tests and `tsc` pass. Repo hygiene, IPC contract, turn-end, window opacity and dead-code gates pass. Each fix was broken once and a test caught it (11 of 11).

The working tree also held other uncommitted changes (audio and turn-detection files), so these results are for the tree as it was, not for these changes alone.

## Not done, not verified
* Not run live: no spoken session, no real send.
* The send itself still needs the WhatsApp bridge (not running on 2026-11-29), and whether it accepts a spoken name such as "mom" as the recipient is unchecked.
* The draft can only leave through WhatsApp; it is held 30 minutes after "done" and lost on restart.
* Room noise and TV speech are still written into the draft.
