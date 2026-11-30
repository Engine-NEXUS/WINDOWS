# 198 — Hand Mode: alignment and production-readiness plan

**Status: partly implemented 2026-11-30 (most of A1, A2, A4 and parts of A0, A3, A6 in source; nothing run live): [change 210](../changes/210-hand-mode-pointer-alignment-first-phases.md).** Evidence, audit and synthetic numbers: [research 03](../research/hand-mode/03-alignment-audit-and-synthetic-bench-2026-11-29.md). This plan narrows and re-orders [feature 150](150-hand-mode-production-refactor-implementation-plan.md) (lifecycle/latency refactor), which stays valid for its H2–H4 safety work; feature 118 stays the interaction record.

## Verdict on current readiness

**Not production ready.** Safety basics are good (held buttons released on every stop path, stale frames rejected, protected/elevated foreground refused) and 94/94 Rust hand tests and 55/55 frontend tests pass. But the pointer is not aligned: no low-speed precision gain, a velocity lead that overshoots fast stops by tens of pixels, a tilted palm that locks the pointer and switches tabs, a hover that disarms the pointer, snapping the engine and preview do not know about, and safety/snap judged against the foreground window instead of the window under the click. Multi-monitor injection is suspected broken. No live measurement exists on disk.

## Recommended method (one choice)

**Relative pointer driven by the palm centre, One Euro filter, a Windows-style precision gain curve, no velocity lead at low speed, capture-time clock, click locked at the pre-pinch position (keep the 150 ms rewind), snap shown before the click and fed back into the engine.**

Synthetic support (1080p, 30 fps, same assumed noise; method E vs current A): still-hand jitter sd **5.4 → 1.9 px** (max 13.3 → 4.6); fast-stop overshoot **91.5 → 3.5 px**; click error after a 150 ms dwell **7.1 → 1.4 px** median (p90 14.6 → 3.2); simulated 12 px target hit rate **45 % → 100 %** (15 fps: 35 % → 98 %); 24 px targets 100 % both, median time 2,562 → 2,385 ms. Cost: about **+36 ms** lag at mid-movement from dropping the lead. Absolute mapping (box 0.5) was faster on big targets but hit only 72 % of 12 px targets, so it is not the default. These are synthetic; Phase A5 decides with real data.

**References and licences (2026-11-30):** [research 04](../research/hand-mode/04-open-source-and-papers-2026-11-30.md). No whole project is cloned in. Additions from it: A1 compares stricter rules with a small landmark classifier trained on the owner's traces; A2 tunes the 1€ settings by replay and tests offset recovery; A3 adds score-based snapping as a second candidate; A5 adds dwell click and hand-on-desk variants.

## Phases

Each phase ends with its gate; a phase is not done on synthetic numbers alone where the gate says live.

### A0 — Evidence first (no behaviour change)

- Route `[HAND]` metric/pose lines through `tracing` as well as stdout so they reach `logs/nexus.log` (today they are lost unless the console was captured).
- Add an opt-in **pointer trace** next to `hand_trace.jsonl`: per frame capture time, arrival time, filtered palm, cursor out, pose, pinch ratio, and per click the lock point, snapped point and injected point. Numbers only, size-capped, off by default.
- Keep the synthetic bench as a committed dev tool (`src-tauri/dev_tools/hand_bench.rs`, `[[example]]`, like `uia_probe`) so every later change is re-run against the same scenarios; add a replay mode that feeds a recorded `hand_trace.jsonl` instead of synthetic hands.
- Fix the `focus_mode` test race (shared test lock) so the hand suite runs clean in one process.
- **Files:** `hand/mod.rs`, new `dev_tools/hand_bench.rs`, `Cargo.toml` (`[[example]]` only), `focus_mode.rs` tests.
- **Gate:** owner records one 5-minute session with the trace on; the bench replays it; baseline numbers for jitter, overshoot, click offset and fps are written into the research record.

### A1 — Remove the two state-machine conflicts (largest user-visible errors)

- **Tilted palm vs tab gesture:** a blade pose only engages after it differs from the pointing pose in a way a tilted palm does not (require pinky ratio clearly curled, e.g. < 1.0, *and* the hand to be still at engagement); never lock the pointer for a Three blade that has not engaged; consider gestures default **off** until the owner confirms them live.
- **Hover vs palm-hold disarm:** replace "open palm still 1.5 s" with an explicit gesture that does not occur while aiming (e.g. the existing fist-hold, or palm held still *and* facing away / hand raised to the top of the frame), or lengthen it with a visible countdown that starts only after 3 s. Owner decides (open question 1).
- Make the engine doc comment, `mod.rs` header, chip text and AGENTS agree on the arm/disarm gestures.
- **Files:** `hand/pose.rs`, `hand/engine.rs`, `hand/gesture.rs`, `stage/handOverlayModel.ts`.
- **Gate:** bench S5 = cursor moves on every frame with a tilted palm and fires 0 commands; S6 = no disarm during 10 s hover; existing gesture tests still pass; mutation check (revert each rule, a test fails).

### A2 — Precision gain, no lead at low speed, capture clock

- Gain curve: low-speed gain ≈ 1.0 screen-width per camera-width at 1.0× sensitivity rising to today's maximum (≈ 7.7) with a smooth ramp; keep Windows pointer speed / precision scaling. Expose one "pointer speed" slider in Command Hub instead of raw constants.
- Lead: off below a speed threshold and decayed to zero within one frame when speed drops; or removed entirely (A/B in A5).
- Engine time from `t_capture_epoch_ms` mapped to the session clock (monotonic, clamped to arrival), used for One Euro, speed and gestures.
- **Files:** `hand/engine.rs` (`move_cursor`, `lead`, config defaults), `hand/mod.rs` (`hand_frame` clock), settings in `NexusSettings`, `HandModeSection.tsx`.
- **Gate (synthetic):** still jitter ≤ 2.5 px sd at assumed noise; fast-stop overshoot ≤ 10 px; 12 px simulated hit ≥ 95 % at 30 and 15 fps; no regression in drag/scroll/gesture tests. **Gate (live, A5):** see acceptance table.

### A3 — Click alignment and snapping that the user can see

- Keep the 150 ms rewind; add pinch-onset freeze only if the A0 trace shows palm drift during the pinch above 3 px.
- Snap: compute the snap candidate while the pinch closes, show it (ring/outline on the target in preview *and* live), inject exactly the shown point, then **seed the engine cursor with the injected point** so the next move does not jump back.
- Use `WindowFromPoint` at the injection point for both the safety guard and the UIA control list; refuse if that window is protected/elevated even when the foreground window is not.
- Preview mode runs the same snap logic so the ring/ripple equals the live click point.
- **Files:** `hand/mod.rs` (output thread, guard), `hand/snap.rs`, `screen.rs` (point-scoped actionables API, existing voice path untouched), `stage/HandOverlay.tsx`, `handOverlayModel.ts`.
- **Gate:** unit tests for point-scoped guard and snap feedback; ring position == injected position in a recorded preview session; no cursor jump after a snapped click in the trace.

### A4 — Multi-monitor and DPI correctness

- Inject with `MOUSEEVENTF_VIRTUALDESK` (own `SendInput` wrapper, or `SetCursorPos` with physical coordinates in a per-monitor-DPI-aware thread) instead of enigo's primary-only absolute move; read back `GetCursorPos` and log any mismatch.
- Keep `Mon` mapping; add a test matrix for left/right/stacked monitors with mixed scale using physical coordinates; overlay ring only on the primary monitor stays documented (or extend the stage later).
- **Files:** `hand/mod.rs` (output), possibly `shortcuts/exec.rs` for a shared SendInput helper.
- **Gate (live, owner):** cursor crosses to and clicks on a second monitor (including negative x) at 100/125/150 %; no false `mouse` takeover disarms.

### A5 — Live alignment trial (decides the method)

Run the protocol below with the release build. Compare at least: current (A), recommended (E-style), E without rewind, and absolute box 0.5. Pick the default from the numbers; record rejected variants.

### A6 — Remaining production hardening (from plan 150, re-scoped)

- Session ends (camera off, wake unsuppressed) when no frame arrives for N seconds while disarmed, and when the camera track ends (`reader.read()` done) — report the error.
- Alt backstop timer checked on every loop iteration, not only on idle.
- Esc: register only while a drag/press/switcher is active, or use a hand gesture/voice for disarm so apps keep Esc.
- Linux: remove the duplicate `guard_now` so the crate compiles; keep preview-only.
- Release gate from plan 150 H7 (fresh build provenance, 20-minute live session, zero stuck buttons/keys, zero clicks into protected windows).

## Live alignment protocol (owner, about 25 minutes)

Tool to build in A0/A5: a dev page `frontend/hand-fitts.html` (Vite playground, opened in a normal browser window, fully local) implementing **ISO 9241-411 multidirectional tapping**: 13 circular targets on a ring; amplitudes 256 / 512 / 768 px; widths 16 / 32 / 64 px (9 conditions, 13 selections each, 1 practice + 2 measured blocks); targets highlight in order; records click positions, times and misses, computes effective width/throughput (Soukoreff & MacKenzie), and saves a JSON file locally. Plus three fixed tests: 3 s still-hand hold over a crosshair, 10 s hover over a button (must not disarm), 20 drags of a 32 px handle into a 64 px slot.

Conditions: bright room on charger (required); dim room on battery (required); 125 % scaling; second monitor (if owned). Same chair distance (about 50–60 cm). Trace on.

| Measure | Pass (Windows release) |
|---|---|
| Click placement, W = 32 px | ≥ 95 % inside target; error rate ≤ 5 % |
| Click placement, W = 16 px | ≥ 85 % inside target |
| Click offset from the point shown at pinch start | ≤ 6 px median, ≤ 12 px p95 |
| Still-hand jitter over 3 s | ≤ 2 px sd, ≤ 6 px max deviation |
| Overshoot after a fast stop | ≤ 10 px median |
| Effective throughput | ≥ 1.5 bits/s (report; touchpad-class target ≥ 2) |
| Hover 10 s | no disarm, no click |
| False clicks / gestures | < 1 per 10 minutes of pointing |
| Drag drop inside slot | ≥ 18 / 20, zero stuck button |
| Capture → OS output | ≤ 80 ms median, p95 reported (lower bound on track frames) |

A condition that fails is fixed and re-run, or the supported condition is narrowed in writing; it is never averaged away.

## Risks

- The synthetic noise model may be far from real MediaPipe jitter; the precision gain could feel slow for some users (mitigation: one speed slider, owner feel check).
- Removing the lead makes the cursor visibly trail fast moves by ~35 ms; may need the fast-phase-only lead.
- Changing gesture engagement may make the 3-finger tab gesture harder to trigger.
- `WindowFromPoint` may return child/overlay windows (including NEXUS's own stage); must skip our own windows.
- Own SendInput path must keep the protected/elevated refusal and release-on-stop guarantees; mutation-check them.
- Other sessions edit `engine.rs`, `mod.rs`, `commands.rs`; patch narrowly and re-read before editing.

## What only the owner can test or decide

1. Disarm gesture: keep palm-hold (longer, visible countdown) or switch to fist-hold / another gesture? Keep gestures on by default?
2. Feel: precision gain vs current; lead on fast moves or not (A5 blind A/B).
3. Run the live protocol, including a dim/battery session and a second monitor if available.
4. Whether global Esc capture while armed is acceptable.
5. Whether absolute mapping should exist as an option at all.
6. Enable the pointer trace for one session and share the numbers (data stays local).

## Files written by this plan

None in source. Documents: this file and the research record.
