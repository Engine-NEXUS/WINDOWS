# 217 — Hands-free typing says it is on (2026-11-29)

Live test of 216: hands-free typing worked, but its start sound was the wake sound again, so it was unclear when to speak. The log showed the microphone opening about 0.7 s after "type for me" with nothing else said.

## Changed
| Before | Now |
|---|---|
| The wake sound marked the start | NEXUS says "Ghostwriter on, sir." or "Ghostwriter initialized, sir.", in turn (`start_line`); both are stock voice lines, ready without synthesis delay after the first rendering |
| The microphone opened about 0.15 s after the command (about 0.7 s measured) | It opens when the line has been spoken: 150 ms voice tail instead of 500 ms for this line only (`speech_tail`), then 150 ms settle (`START_SETTLE`). Other notices keep their longer waits |
| The screen reset the orb after any spoken line | After the start line the orb goes straight to listening and is not reset or hidden (`typing_start_` request ids, `finishSpokenResult`) |
| — | If the microphone picks up the whole start line as the first sentence, it is not typed |
| — | If the line is never heard within 2.5 s, the wake sound marks the start instead |

Unchanged: with no text box at the start, NEXUS says "Click into a text box, sir." (no start line); holding Ctrl+Space; Ghost Mode's own line.

This replaces the "wake sound marks the start" row of [216](216-hands-free-finds-the-box.md).

## Verified
Rust 3711 passed, 0 failed, 40 ignored; the mock-wake build check; frontend 1380 tests and type check; repo hygiene, IPC contract, turn-end, window opacity, dead-code and desktop-control contract checks. Seven rules were broken one at a time and a test caught each (two checks first passed with the rule broken because they matched their own strings; they were fixed and rerun).

## Not verified
* Not run live: how long after the line the microphone really opens, whether words spoken right after it are complete, and whether the speaker tail is picked up on speakers or Bluetooth.
