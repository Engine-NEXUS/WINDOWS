# 210 — Hand Mode: precise pointer, gesture conflict, click and screen alignment (2026-11-30)

Implements the first part of [plan 198](../features/198-hand-mode-alignment-production-plan.md), from [research 03](../research/hand-mode/03-alignment-audit-and-synthetic-bench-2026-11-29.md) and [research 04](../research/hand-mode/04-open-source-and-papers-2026-11-30.md). No third-party code was copied. **Source and tests only: not built into the app, never run with a camera or a hand.**

## Changed

| Area | Before | Now |
|---|---|---|
| Pointer speed | gain 2.4 even for a slow hand | 1.0 for a slow hand, same top (about 7.7). "Enhance pointer precision" off keeps the old flat curve |
| Prediction lead | up to 4 % of the frame | none |
| Old feel | — | setting `handClassicPointer` ("Classic Pointer Feel"), read when the pointer is switched on |
| Clock | time of arrival | time of camera capture, always increasing |
| Tilted palm | counted as the three-finger tab gesture | gesture needs the pinky clearly folded |
| Snapped click | cursor jumped back on the next movement | engine and queued moves follow the snapped point |
| Click safety | foreground window only | also the window under the point (click, drag, scroll, voice "click here") |
| Snapping | foreground controls used for any point | only when the point is in the foreground window (or one of ours) |
| Second monitor | absolute moves mapped to the primary monitor | `SendInput` across the whole virtual desktop |
| Camera gone | mode stayed on | ends after 45 s without frames, or at once when the camera track ends |
| Alt backstop | only checked when the queue was idle | checked on every pass |
| Logs | `println!` (not in `nexus.log` with a console) | `tracing` |
| Landmark trace (`handTrace`) | landmarks | also arrival time, cursor, pose, pinch and decisions |
| Other | duplicate Linux `guard_now`; wrong arm-gesture comment; racing Focus Mode tests | fixed |

The bench is now a dev tool: `scripts/hand-bench` (`cargo run --release`).

## Synthetic bench (same assumed noise, 1920×1080; not a camera)

| Measure | Before | Now |
|---|---|---|
| Still-hand jitter sd, 30 fps | 5.4 px | 1.9 px |
| Fast-stop overshoot | 91.5 px | 3.5 px |
| Click error, 150 ms pause, 30 fps, median | 7.1 px | 1.4 px |
| Click error, **no pause**, 30 fps, median | 6.1 px | **11.0 px (worse)** |
| 12 px target hit, 30 / 15 fps | 45 / 35 % | 100 / 98 % |
| Mid-movement lag, fast move | 37 ms | **73 ms (worse)** |
| Tilted palm: gesture commands | 2 | 0 |

## Checks

Rust library 3,749 passed, 1 failed, 48 skipped: the failure was `stt_groq::tests::the_interim_request_goes_to_the_large_model…`, which passed when run alone and is not in code changed here. Hand and Focus tests 124/124. Six mutations (tilted palm, lead, snap shift, queued moves, virtual-desktop rounding, capture clock) each failed a test. Frontend type check, 1,320 tests, turn-end, hygiene, IPC, opacity and dead-code gates passed (the frontend run included another session's uncommitted speech-pill edits).

## Not done

- **Hover still switches the pointer off** after 1.5 s of still palm: needs the owner's choice of gesture.
- Showing the snap target before the click, and snapping in preview mode.
- Global Esc capture, gesture defaults, a classifier for poses.
- Live trial (plan phase A5): tapping page, real hand, dim light, second monitor, 125/150 % scaling.

## Rebuild and smoke test (2026-12-01)

Built from commit `27ab62f` plus the other session's uncommitted speech-pill edits. Isolated debug copy on a hidden desktop: `scripts/test-isolated-app.mjs` 33/33. Same copy with Chromium's fake camera: Hand Mode started and stopped twice (model loaded, GPU delegate, frames reached Rust, pointer never armed), the new setting survived a full Save, and stopping the camera track ended the mode. Release build (`custom-protocol,admin-brain`) into `D:/nexus-screen-target/release`, **not launched**: it has the same identity as the running app. Frontend 1,320/1,320; `AlertsPage.test.tsx` fails between 00:00 and 01:00 local time (it expects "Today" for an alert one hour old). Rust tests not repeated (no Rust change since the run above). Still no real camera or hand.

Installed on the owner machine the same day; full record: [research 05](../research/hand-mode/05-alignment-research-plan-and-implementation.md).
