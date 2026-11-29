# Change 205: in-app test of changes 202-204, four defects found and fixed

Date: 2026-11-26. Working tree, not committed.

## Method

Release build of the working tree (`D:\nexus-test-target`, `custom-protocol,admin-brain`) run with
`scripts/run-hidden-test.ps1` (hidden desktop, `NEXUS_QUIET=1`). Text turns were injected through
`orchestrator_process` (after speech-to-text) and timed from inside the stage page (`orchestrator:event`,
`tts:caption`, `answer:final`). Cancels were emulated the way the app performs them: hotkey = `orchestrator_cancel`
+ `stop_tts` + `orb:cancel`; spoken "stop" = `orchestrator_cancel` + `tts:stop`. Real microphone, real speakers and
audible quality were **not** tested.

## Results

Latency (`duplex-in-app-after-20261126.json`, 5 questions per setup, small sample):

| Setup | first answer audio, median |
|---|---|
| Both settings off (old path) | 1476 ms |
| Edge audio streaming only | 2255 ms |
| Edge streaming + streamed answers | **871 ms** |

- Any first sound is ~850 ms in all three, because the stock acknowledgement ("Working on it sir", ~1.9 s) plays
  first and **the answer waits for it to finish** (~1.4-2.3 s to answer audio whenever it plays). The B row is
  dominated by this (an ack played in all 5), so it does not show Edge streaming alone being slower. Suppressing the
  ack once answer text is arriving (planned in feature 195 C1) is not built.
- Chosen voices: Groq (terms not accepted) and ElevenLabs (no key) fell back to Edge. Local Kokoro speaks after
  the fix below, with first audio after 5.5-12.6 s.
- Settings page: Voice Engine renders at 365 px with no horizontal scroll; warnings for missing keys show; Save
  persists `voiceProvider` and keeps `streamAnswers` / `edgeAudioStream` (`voice-engine.png` was reviewed).
- Not testable by injection: local command replies such as "hello" (a session-less turn does not execute them).

## Defects found and fixed

1. **A Settings Save deleted the stored Groq / Gemini / Cerebras key** (pre-existing). `save_settings` called
   `auth_vault::set_api_key` with the form value, and an empty string clears the credential; the key fields are
   normally empty. It happened in this test: after the Save check, preflight reported "Groq missing" and the
   Credential Manager entry was gone. **The owner's Groq key must be entered again.** Fix: the direct keychain writes
   were removed (`handle_save_key` already stores non-empty keys and keeps keys on empty input); wiring pin
   `settings_save_never_writes_the_keychain_directly`.
2. **A slow voice was cancelled before it spoke.** The orb idle watchdog reset any `speaking` state with no audio for
   4 s and called `orchestrator_cancel`; Kokoro takes 8.6-13 s per sentence, so it was always silent (0 audio, 2/2).
   Fix: while a line is still being synthesized the limit is 30 s (`speechPending`). 3 tests. After: speaks 2/2.
3. **An answer could be spoken after a cancel** (pre-existing, non-streamed path): a cancel during the thinking stage
   still emitted the `Result` ("Here is the response in the sidebar, sir." played after the stop, 2/2). Fix: the
   cancelled turn is dropped before the `Result` is emitted.
4. **Spoken "stop" did not cancel a reply waiting behind the acknowledgement**: `tts:stop` only stopped current audio.
   Fix: a stop counter checked by the deferred reply.

Also: the `[TTS] streaming reply: engine=` log said `edge` for a chosen voice; now `chosen`.

After the fixes: no audio after the stop in all hotkey-style tests (7 turns, streamed and old path) and spoken-stop
tests (9 turns). The spoken-stop runs happened after the Groq key was gone, so they exercised the non-streamed path
only. Fix 4 has no unit test.

Checks: Rust lib 3417 passed, the same 2 pre-existing wakeword failures; frontend 1261; dead-code, IPC, turn-end,
hygiene gates pass. The Rust fix 1 was made after the last app build, so it has not been run inside the app.
