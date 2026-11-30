# Hand Mode alignment: code audit, test run, synthetic bench, method research (2026-11-29)

**Status: research and measurement only.** No source, config or setting was changed. Nothing here was run with a camera, a real hand or the app. All bench numbers are from **synthetic** landmark traces pushed through the real engine; they rank methods under stated assumptions and do not prove real-camera accuracy. The plan built on this record is [feature 198](../../features/198-hand-mode-alignment-production-plan.md). Earlier records: [01](01-camera-attention-hand-pointer-and-gestures-research.md), [02](02-production-refactor-research-2026-10-21.md), [feature 118](../../features/118-hand-mode-master-compendium.md), [feature 150](../../features/150-hand-mode-production-refactor-implementation-plan.md).

## 1. What "perfectly aligned" is taken to mean

Primary reading (most recommendations serve this): **the pointer goes where the user means and the click lands on the target they were aiming at.** That breaks into: hand-to-screen mapping and gain, still-hand jitter, lag and overshoot when the hand stops, drift at the click moment, snapping, multi-monitor/DPI, and agreement between what is shown (preview ring, ripple) and what the OS actually receives.

Secondary reading: the on-screen Hand Mode UI (chip, ring, ripple) is placed correctly. The audit found the stage covers the full primary monitor (`stage.rs:318-326`) and the ring scales cursor by viewport/monitor (`handOverlayModel.ts:69-74`), so overlay placement is consistent on the primary monitor; the ring/ripple disagreement with the real click (snap) is the only overlay-alignment defect found. Each finding below is tagged **[P]** (pointer/click) or **[U]** (overlay/UI).

## 2. Tests that were run

| Suite | Command | Result |
|---|---|---|
| Rust hand + focus | `cargo test --lib --features custom-protocol,admin-brain -- hand:: focus_mode:: focus_throttle::` (src-tauri, current dirty tree) | Compiled after the merge (14 min cold). **116 passed, 1 failed**: `focus_mode::tests::paused_mirror_matches` |
| Rust hand only | `... -- hand::` | **94/94 passed** |
| Rust focus only | `... -- focus_mode::` serial and parallel | 8/8 both times |
| Frontend | `npx vitest run src/hand src/stage/handOverlayModel.test.ts src/stage/handOverlayModelBoundaries.test.ts` | **55/55 passed** (3 files) |

The `paused_mirror_matches` failure only appears when run together with other tests: it reads the process-global Focus Mode controller that `focus_throttle` tests also acquire/release. It is a test-isolation race (suspected, high confidence), not a hand defect; it needs a shared test lock like other global-state suites use.

**Real field data:** none usable on this machine. `%APPDATA%\com.nexus.assistant\hand_trace.jsonl` does not exist (`handTrace` off), and the `[HAND]` metrics are `println!` lines that never reach `logs\nexus.log` (that file only has the wake-suppression warnings from Hand Mode sessions on 2026-11-23 and 2026-11-25). So the field numbers in feature 118 cannot be re-checked from disk. This is itself a gap: the evidence the plan needs is lost unless someone captured the console.

## 3. Code audit

Confidence: **C** = confirmed by reading the code and/or the bench; **S** = suspected, needs a test or the device.

### 3.1 Alignment defects

1. **[P] C — No precision zone in the gain curve.** `engine.rs:649-663`: cursor delta = hand delta × monitor width × `base_gain` (2.4) × sensitivity × (1 + accel × curve). The curve only *raises* gain with speed, so a still or slowly aiming hand gets the full 2.4 screen-widths per camera-width (4,608 px per frame-width on 1080p). Mouse ballistics use a gain *below* the fast gain at low speed (Windows pointer ballistics, see §5). Bench: still-hand jitter sd 5.4 px, max deviation 13 px; 12 px targets hit 45 % (30 fps) / 35 % (15 fps).
2. **[P] C — Velocity lead overshoots every fast stop.** `engine.rs:400-415` leads the filtered palm by 70 % of the measured latency, clamp 0.04 frame (≈184 px at 1080p); when the hand stops the lead decays and the cursor springs back. Bench: fast stop overshoot **91.5 px** (no lead: 8 px), slow stop 13.8 px. The lead does buy ≈36 ms less lag at the 50 % point (37 vs 73 ms).
3. **[P] C — Engine clock is arrival time, not capture time.** `mod.rs:853` uses `started.elapsed()` at IPC arrival; the capture timestamp is available (`mod.rs:855`) but only feeds the lead amount. Inference and IPC jitter enter the One Euro `dt`, the speed estimate and therefore the acceleration curve. Bench effect is modest (fast overshoot 91.5 → 74 px with capture clock), but it is free to fix.
4. **[P] C — A tilted palm locks the pointer and switches tabs.** `pose::pose` counts 3 straight fingers + avg ≥ 1.2 as Palm (the field-test-2 tilted palm, `pose.rs:85-88`), but `blade_pose` calls the same hand `Blade::Three` (`pose.rs:116-123`), gestures are on by default (`mod.rs:1147`), and any blade pose locks the cursor (`engine.rs:611-630`). Bench S5: a tilted palm moving 0.12 frame twice: **0 frames of cursor movement, 82 locked frames, 2 tab-switch commands fired.**
5. **[P] C — Holding still to aim or read disarms the pointer.** `engine.rs:553-580`: after any non-palm pose (a fist pause, a pinch frame classified Other, a scroll) an open palm held within 0.02 frame for 1.5 s disarms. Aiming and hovering *is* holding an open palm still. Bench S6: fist pause, aim, hover → disarmed. Users then have to show three palms again.
6. **[P][U] C — Snapping is invisible to the engine and the preview.** The output thread snaps a click to the nearest control (`mod.rs:575`) but the engine keeps its unsnapped cursor, so the next `Move` jumps the real cursor back up to `SNAP_RADIUS_PX` 36 px (`mod.rs:51`). Preview mode never snaps (snap runs only in the live output thread), so the preview ring/ripple (`HandOverlay.tsx:77-85`) shows a different click point than live mode would use.
7. **[P] C — Snap and safety use the foreground window, not the window under the point.** `snapped()` → `screen::list_actionables()` (foreground window, AGENTS E0.5) and `guard_now()` → `GetForegroundWindow` (`mod.rs:280-297`). A click on a visible background window is snapped against the wrong control list and guarded by the wrong window's title/elevation. Safety gap as well as alignment gap.
8. **[P] S (medium) — Multi-monitor injection may not land where the engine thinks.** enigo 0.5 `move_mouse(Abs)` normalises to `SM_CXSCREEN/SM_CYSCREEN` without `MOUSEEVENTF_VIRTUALDESK` (enigo `win_impl.rs:162-176`, its own TODO). Per Microsoft's SendInput/mouse_event documentation, absolute coordinates without that flag map to the primary display. The engine happily computes coordinates on a secondary or negative-x monitor (`engine.rs:74-92`). Likely result: cursor pinned/clamped on the primary monitor and the takeover check (`mod.rs:1342-1351`) seeing a > 40 px difference and disarming with reason `mouse`. Needs a two-monitor test.
9. **[P] C (minor) — Relative cursor wanders slowly with a still hand.** Speed-dependent gain means noise deltas do not cancel. Bench: mean position wandered 2.5 px median (4.2 p90) over 20 s; precision gain halves it.
10. **[P] C (minor) — Rewind and onset.** The 150 ms rewind (`engine.rs:676-689`) works (removing it raised click error from 7 → 8.5 px median with the current gain). With a precision gain, rewind 150, rewind 0 and an "onset freeze" all give 1.4–2 px; the rewind is not the bottleneck, the gain is.

### 3.2 Safety and lifecycle

11. **C — Alt safety timer can be starved.** The 12 s Alt release backstop only runs on `recv_timeout` (`mod.rs:542-549`); a steady stream of output messages postpones it. The engine's own 10 s switcher timeout and stop/disarm paths still release Alt, so this is the last line only. Low.
12. **C — A dead camera with a disarmed engine keeps the session alive.** Idle exit is decided inside `Engine::step` (`engine.rs:532-535`), which needs frames. If the track ends (`main.ts:388-389` breaks silently) or inference hangs, the watchdog only warns at 12 s (`mod.rs:1333-1336`); the mode, wake suppression and the window stay on indefinitely. Camera state then depends on why frames stopped. Medium.
13. **C — Global Esc is swallowed while armed.** `register_esc` (`mod.rs:667-677`) registers Escape system-wide while armed; apps do not receive Esc during a Hand Mode session. Usability, documented as intended in AGENTS but not production-friendly. Low/medium.
14. **C — Linux build: duplicate `guard_now`.** Two identical `#[cfg(not(any(windows, macos)))] fn guard_now` (`mod.rs:299-302`, `336-339`) — a duplicate-definition error on Linux. Not compiled here.
15. **C — Docs disagree with code.** `engine.rs:10` and the tests say three palms arm and a held palm disarms; `mod.rs:7` and AGENTS say palm-fist-palm-fist and fist-hold disarm. Users and future agents get the wrong instructions.
16. Verified OK: held buttons are released on stop/disarm/hand-lost/stall (`engine.rs:463-480`, `mod.rs:179-193`, `1337-1340`); stale/out-of-order frames rejected (`mod.rs:116-125`); TTS never under the session lock; `hand-cap` is in `tauri.conf.json` (H1 item of plan 150 is done in HEAD).

## 4. Synthetic bench

### 4.1 How it works

A throwaway Rust crate compiled `hand/{filter,pose,gesture,engine,snap}.rs` **by path, read-only** and drove `Engine::step` with generated landmarks. To recreate: make a crate whose `lib.rs` declares `pub mod hand { #[path = ".../src-tauri/src/hand/filter.rs"] pub mod filter; ... }` for those five files (dependency `serde` with `derive`), then a `main.rs` with:

- **Hand:** NEXUS's own fixture geometry (`pose.rs` fixtures) translated so the palm centre follows a trajectory; pinch = thumb tip interpolated from open to the index tip; "tilted" = pinky tip at ratio ≈ 1.08; fist = all fingers curled.
- **Noise (assumption, not measured):** per frame, common-mode AR(1) jitter σ = 0.0012 frame (ρ 0.6) plus independent per-landmark σ = 0.0015. Sensitivity run at ×0.5 and ×2.
- **Timing:** 30 or 15 fps capture; capture → Rust arrival = 35 ms + U(0, 40) ms; engine clock = arrival (current) or capture; lead = 0.7 × EMA latency as in `mod.rs:857-858`.
- **Shown cursor:** the newest output whose arrival time has passed.
- **Simulated user (S4):** observes the shown cursor, plans minimum-jerk submovements (duration 180 + 90·log2(1 + amplitude/0.004) ms, 6 % amplitude noise, 0.0015 endpoint noise, 150 ms reaction), learns the effective gain, pinches when the cursor is inside 35 % of the target radius on two looks. A crude stand-in for ISO 9241-411 tapping.
- **Methods:** A current; B capture clock; C no lead; D capture clock + no lead; E = D + precision gain (base 1.0, accel 6.7: same 7.7 maximum as today, ~2.4× lower at rest); F = E + onset-freeze click (cursor frozen at the frame before the pinch ratio fell below 0.9); H/I absolute box 0.5/0.35 frame-widths; J = E + stronger One Euro (0.8 Hz / β 10); K = E rewind 0; L = A rewind 0.

### 4.2 Results (synthetic, 1920×1080 unless noted)

**Still hand** (sd / max deviation px, 30 fps): A 5.4 / 13.3; C 4.6 / 11.4; D 4.6 / 11.0; **E 1.9 / 4.6**; H 3.8 / 9.4; I 5.5 / 13.3; J 1.6 / 3.7. At 15 fps all are within ~10 %. Current method by screen: 1366 → 3.8 px, 1920 → 5.3, 3840 → 10.5 px (the gain scales with monitor pixels, so the error is the same *physical* size; at ×2 noise 4K reaches 22.6 px sd).

**Reach and stop** (30 fps; overshoot px / lag at 50 % travel ms):

| method | slow move | fast move |
|---|---|---|
| A current | 13.8 / 63 | **91.5** / 37 |
| B capture clock | 13.2 / 57 | 74.4 / 37 |
| D no lead | 6.9 / 93 | 8.5 / 73 |
| E precision gain | 2.8 / 93 | 3.5 / 73 |
| H absolute 0.5 | 5.7 / 93 | 7.1 / 78 |
| J stronger filter | 2.1 / 120 | 2.9 / 73 |

**Click error vs the cursor shown when the pinch began** (median / p90 px, 30 fps, 150 ms dwell after stopping): A 7.1 / 14.6; L (no rewind) 8.5 / 20.2; D 3.6 / 7.6; **E 1.4 / 3.2**; F 2.0 / 4.0; H 3.2 / 7.3; J 1.0 / 2.0. With 0 ms dwell every method errs 6–30 px because the shown cursor is still moving; a 0.005-frame pinch-coupled palm drift changed results by < 0.5 px (the lock happens early in the pinch). With 400 ms dwell: A 4.2, E 1.0.

**Closed-loop acquisition** (hit % / median time ms, 30 fps; 15 fps in brackets):

| target | A current | D | E precision | F onset | H abs 0.5 | J |
|---|---|---|---|---|---|---|
| D400 W48 | 100 / 1830 | 100 / 1845 | 100 / 1964 | 100 / 1802 | 100 / 1638 | 100 / 1804 |
| D400 W24 | 100 / 2562 (88) | 98 / 2614 | 100 / 2385 (100) | 100 / 2241 | 95 / 2046 | 100 / 2240 |
| D900 W24 | 92 / 2729 | 98 / 2861 | 100 / 2843 | 100 / 2675 | 100 / 2205 | 100 / 3030 |
| D400 W12 | **45** / 5762 (35) | 60 / 3967 | **100** / 2792 (98) | 100 / 2620 (98) | 72 / 2897 | 100 / 2620 |

Reading: absolute mapping is fastest for big targets (no clutching, constant gain) but loses on 12 px targets because its constant gain (3,840 px per frame-width) amplifies noise more than a relative pointer at low speed. The lead and the missing precision zone together cost most of the small-target accuracy. The bench user never clutches, never has the hand near the frame edge, and has perfect perception; real throughput will be lower.

**Gesture and disarm conflicts:** S5 and S6 above (tilted palm locked + 2 tab switches; hover disarmed).

### 4.3 What the bench cannot say

Real MediaPipe noise spectrum and its dependence on light, distance, skin tone and camera; real pinch-coupled palm motion; whether the user perceives 36 ms extra lag after removing the lead; real hit rates; camera fps on battery; multi-monitor injection. Those need the live protocol in plan 198.

## 5. Methods from published work and permissive projects

Sources below were not re-fetched in this session (no web access was used, to keep prompts down); they are cited from the published literature and the earlier NEXUS research records, and should be checked before quoting numbers.

- **Filtering.** One Euro filter (Casiez, Roussel, Vogel, CHI 2012) remains the standard for interactive pointers; the authors' tuning procedure is: set β = 0, lower min_cutoff until still jitter is acceptable, then raise β until fast lag is acceptable. Kalman / constant-velocity filters give prediction but add overshoot on stops, which matches the bench. MediaPipe's own landmark smoothing (in its graph) is one-euro-like; NEXUS filters only the palm centre, which is the right point.
- **Control-display gain.** Casiez, Vogel, Balakrishnan, Cockburn (2008) "The impact of control-display gain on user performance in pointing tasks": performance degrades at very high and very low gains; small targets need low gain at low speed. Microsoft "Pointer ballistics for Windows XP" describes the speed-dependent curve Windows uses (gain rising with device speed). Both support a precision zone (feature E).
- **Relative vs absolute.** Absolute (direct) mapping avoids clutching and is natural for large targets; relative with ballistics is better for precision on small targets and large screens (literature on mid-air pointing, e.g. Vogel & Balakrishnan 2005 "Distant freehand pointing and clicking on very large high resolution displays"; Nancel et al. 2011 on mid-air pan-zoom). The bench agrees. A hybrid ("absolute coarse, relative fine") exists but needs a calibrated box and a mode switch users must learn; not recommended first.
- **Click stabilisation.** Vogel & Balakrishnan 2005 discuss click-induced motion for freehand clicks; common fixes are freezing the cursor at pinch onset (Apple visionOS gaze+pinch targets at gaze, then pinch; Pfeuffer et al. 2017 "Gaze + Pinch") and rewinding to the pre-gesture position (NEXUS does this). Bench: with a sane gain both work; keep the rewind, add onset freeze only if live data show drift.
- **Pinch detection.** Hysteresis on thumb–index distance normalised by palm size (what NEXUS does: 0.38 / 0.6) is the common approach in MediaPipe-based projects; per-user calibration of the open/closed ratio is a cheap improvement.
- **Target assistance.** Bubble cursor (Grossman & Balakrishnan 2005) and sticky/semantic pointing (Blanch et al. 2004) reduce effective target distance or enlarge effective width; NEXUS's 36 px nearest-control snap is a crude form. Assistance must be shown before the click (the cursor or ring visibly highlights the target), otherwise it looks like the click "jumped".
- **Head / gaze assist.** Webcam gaze is too coarse to click with (record 01 §1.3); head pointing (Camera Mouse, Betke et al. 2002; Google Project Gameface, Apache-2.0) is a viable accessibility fallback but a separate feature.
- **Licences.** MediaPipe and Project Gameface are Apache-2.0; the One Euro algorithm is published. `reynaldichernando/pinch` has no licence (record 01): nothing may be copied. No GPL code was looked at for copying.
- **Evaluation standard.** ISO 9241-411 multidirectional tapping with effective throughput (Soukoreff & MacKenzie 2004) is the accepted way to compare pointing devices; values often quoted are mouse ≈ 3.7–4.9 bits/s, touchpad ≈ 1–3 bits/s (unverified here). That is the basis of the live protocol in plan 198.

## 6. Conclusions used by the plan

1. Biggest alignment win: **relative pointer with a real precision zone** (≈ 2.4× lower gain at rest, same top gain). Synthetic: jitter 5.4 → 1.9 px, 12 px hit 45 % → 100 %, click error 7.1 → 1.4 px.
2. **Remove the velocity lead (or limit it to the fast phase with fast decay)**: fast-stop overshoot 91.5 → 3.5 px at the cost of ≈ 36 ms more lag at mid-movement.
3. Engine clock = **capture time**.
4. Two state-machine conflicts must go before any tuning matters: tilted palm = tab gesture, and hover = disarm.
5. Snap must feed back into the engine and the overlay, and safety/snap must use the window under the point.
6. Every one of these needs live confirmation; the synthetic noise model is the weakest assumption.
