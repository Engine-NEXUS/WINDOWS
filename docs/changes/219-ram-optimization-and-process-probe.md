# 219 — Offline command model unloaded when idle, and a RAM log line (2026-11-30)

First written by another coding tool; corrected the same day after a review (Opus 5.5, cross-checked in the code). No RAM saving has been measured live.

## What changed
| Area | Before | After |
|---|---|---|
| Preloading the offline command model (`wakeword_oww.rs`) | Loaded at the start of every capture (about +42 MB measured earlier, `docs/features/132`) | Preloaded only while the network flag says offline. Microphone turns use this model only when offline (`orchestrator.rs`) |
| Idle unload (`nlu_local.rs`) | Stayed loaded until exit | Unloaded after 5 idle minutes by the 60 s network monitor; the next use loads it again |
| Model update (`nlu_local::reload`) | Always loaded the new model | Replaces a model that is in use and restarts its idle clock; an unloaded one stays unloaded and reads the new files on next use |
| RAM log (`ram_probe.rs`) | None | A `[RAM]` line when the offline voice or command model is unloaded. The total adds working sets, so shared pages are counted more than once (an upper bound); commit is NEXUS only, 0 if unreadable |
| Offline voice unload log (`tts_network.rs`) | Said "unloaded" before the unload ran | Said after it |

## Reverted after review
* **Low-memory mode on every dynamic window.** It would have applied to windows while in use (sidebar, Command Hub, agent island, notifications, maps). Microsoft's WebView2 documentation, as read by the reviewer, describes the low target for inactive windows and does not restore it automatically. Only the windows that had it before keep it.
* **Shorter offline voice timings (3 and 5 minutes).** Back to 10 minutes after recovery and 10 idle minutes.
* **`get_process_ram` command.** Nothing called it, so the IPC contract check failed.

## Verified (Windows, offline)
* Rust 3807 passed, 0 failed, 49 ignored (`custom-protocol,admin-brain`, one thread) plus the integration tests; owner-laptop library tests 3796 passed.
* Build checks: default, mock-wake, all targets, family. Dead-code, IPC contract, repo hygiene, turn-end, window opacity, feature registry and work-card checks pass.
* Two rules were broken one at a time (unload keeps the load-once mark; an update always loads) and a new test caught each.
* Frontend code is unchanged by this work.

## Not verified, and limits
* No live RAM measurement, offline turn, or model update.
* The first offline turn after an online stretch may not be preloaded, because the network flag is cached and optimistic; it then loads during the turn (0.3 to 0.7 s per the code comment).
* Older, unchanged: if the offline voice is unloaded between loading and speaking, that sentence can fail silently.
