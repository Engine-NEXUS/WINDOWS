# Hand Mode metrics (how the I axis is measured)

Replay tool: `cargo run --release --example hand_replay -- <trace.jsonl> ...` (source `src-tauri/src/hand_eval.rs`). Record a trace with settings `handTrace: true` (file `hand_trace.jsonl` in the app data folder; numbers only, no images; capped at 20 MB).

| Metric | Definition | Reference to state with it |
|---|---|---|
| False clicks per minute | Clicks the engine made inside a "still" segment (hand held up, no click intended), divided by that segment's minutes; reported with a 95% upper bound (3 / minutes when there were none) | the previous build on the same trace |
| Click hit rate | Intended clicks (target centres, from a page or a list) that got an engine click within 600 ms and within 10 px | the previous build |
| Click error | Pixel distance between each matched click and its target: p50, p95, max | the previous build |
| Extra clicks | Clicks inside a "clicks" segment that matched no intended click | the previous build |
| Jitter | Radial standard deviation of the cursor (px) over a "still" segment after its first half second | the previous build; One Euro defaults from the paper |
| Frame interval and rate | From the trace's own timestamps: p50, p95 interval and mean rate | the camera's stated rate |
| Drags, scroll notches, gestures | Counts per segment | the owner's script |

Rules: a score may rise only from a measurement on a held-out recording (a different session or day than the one used to tune), with the sample size and the interval stated, against the previous build as the reference. Synthetic golden traces prove the tool and guard regressions; they are not evidence about a real hand.

Trace format and segment files: see the header of `hand_eval.rs`. Golden traces: `src-tauri/tests/fixtures/hand/`.
