# 218 — Copilot key: the release always counts; the test build can include the key (2026-11-30)

The Copilot-key wake feature (owner laptop only) was added to the source by other work on 2026-11-30. This record covers a review of it and three changes.

**Rule from the owner:** the Copilot key calls NEXUS on the owner's laptop only. Every other laptop uses Ctrl+Space. Ctrl+Space also stays on the owner's laptop.

## Changed
| Before | Now |
|---|---|
| A release of the Copilot key while Ctrl or Alt was down was passed to Windows and NEXUS kept treating the key as held: the next press did nothing and a hold could run to the 60-second limit (found by reading the code) | Ctrl or Alt only stop a new press from being taken. Once taken, its repeats and its release are taken too (`copilot_key_action`) |
| The unused-code check failed on five items that only the owner-laptop build uses | Those items are compiled only for that build and for tests; the `allow(dead_code)` attribute is gone |
| `--owner-laptop` was refused for the contributor test build | `node nexus.mjs build --owner-laptop` works there too. Still off unless asked for; packaging for other machines still needs the personal profile |

A build made with `--owner-laptop` records that in its build record, so `nexus start` needs the same option (`node nexus.mjs start --owner-laptop`).

## Unchanged protections
The hook is compiled only with `owner-laptop`, and it starts only if the hardware fingerprint matches (`laptop_gate.rs`). The Command Hub switch is hidden elsewhere.

## Tried live on the owner laptop (2026-11-30, build e626ccecc14fc071)
The owner reported that the key works. The log shows taps calling NEXUS and cancelling it, and one hold of 10.5 s whose release arrived and sent the words to the text box once (the field did not confirm them to NEXUS). So this keyboard reports the release when the key comes up.

## Not verified, and limits
* A release with Ctrl or Alt held has not been tried live (covered by a test).
* If Windows never delivers a release (for example the screen locks mid-hold), the next press is still treated as a repeat.
* Not tried on another laptop.
