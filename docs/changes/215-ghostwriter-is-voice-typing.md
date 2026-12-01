# 215 — Ghostwriter is voice typing; dictated words no longer vanish (2026-11-29)

Phases G1 and the phrase switch of G5 from `docs/features/206-ghostwriter-voice-typing-execution-plan.md`. The owner approved removing the draft room. This replaces the room repairs of change 214.

## One name, one engine
"Ghostwriter", "ghost writer", "take a letter", "take dictation", "write this down", "note this down", "start writing" and "scribe" now start hands-free typing into the app in front, like "type for me". "for mom" after them is accepted and ignored. "Done", "stop typing" or "close ghost writer" ends it. The draft room (`ghostwriter.rs`, its sidebar card and its WhatsApp send) is gone.

## Words are typed, or you are told why

| Before | Now |
|---|---|
| Dictation went through the command filter: accents, names, "thanks", repeats were dropped | Its own filter (`stt::evaluate_dictation`) drops only video sign-offs said alone, an echo of the speech prompt, and CJK script |
| Capitals lowercased ("GitHub" became "github", "C++" became "c") | Kept; an ordinary word loses its opening capital only when it continues a sentence |
| A held capture that failed was only logged | Every outcome speaks a line (nothing heard, speech service failed, not your voice, the reason typing was refused) |
| Words lost when the window changed, there was no text box, or typing ended mid-sentence | Kept in memory for 10 minutes and shown on a card with **Copy**, **Type again**, **Dismiss** (`NotTypedCard.tsx`) |
| "The target changed or typing failed" for any error, including a field that did not answer | A distinct reason per cause (`desktop_control::InsertError`). Unreadable "disabled", "hidden" or identity details no longer count as failure; an unreadable **password** flag still refuses. After the text is sent nothing is reported as failed |
| Dictated words written to the log | Only lengths and reason codes (dictation route and Groq log lines) |
| A wake word could start a second turn during hands-free typing, and the router could type too | The wake word is muted while typing; the router types only in Ghost Mode |

Words aimed at a password field or a protected window are neither typed nor shown.

## Verified
Rust library suite 3706 passed, 0 failed, 40 ignored (earlier runs each failed one local-network test once: the webhook click test, then a Groq mock-server test; both passed alone and in the last run). `cargo check` with `mock-wake` passes. Frontend 1379 tests and type check pass. Repo hygiene, IPC contract, turn-end, window opacity and dead-code gates pass (one stale baseline line removed). Twelve rules were broken one at a time and a test caught each. The offline desktop-control contract test passes; the full offline harness was not run.

## Not verified, and limits
* Nothing was run live: no typing into a real app, no card click (it relies on the stage never taking focus), no timing.
* A noise burst that the speech engine hears as "Thank you" can now be typed; the quiet and voice-energy gates are what stop it.
* A held capture cancelled before transcription starts is still dropped without a word.
* If live captions are switched on (off by default), partial words can still reach the log.
* Not built yet: safer insertion and clipboard handling, "new line" in browser chats (can still send), window-checked undo, speed work, dictionary in the speech prompt (plan G2 to G4).
