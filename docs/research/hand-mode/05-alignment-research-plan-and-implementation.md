# Hand Mode alignment: research, plan and implementation (2026-11-29 to 2026-12-01)

Index of all Hand Mode documents and the next actions: [README](README.md).

One record of the whole piece of work on branch `feat/hand-mode-alignment`. Detail lives in:

| Document | Holds |
|---|---|
| [Research 03](03-alignment-audit-and-synthetic-bench-2026-11-29.md) | Code audit, bench method, full findings |
| [Research 04](04-open-source-and-papers-2026-11-30.md) | Open-source projects, licences, papers |
| [Plan 198](../../features/198-hand-mode-alignment-production-plan.md) | Phases, gates, live protocol, risks |
| [Change 210](../../changes/210-hand-mode-pointer-alignment-first-phases.md) | Short change record |

**Status in one line:** the first phases are in source, tested, built and installed on the owner's machine. **No real camera or hand has been used**, so nothing here proves the pointer is better in use. Hand Mode is not production ready yet.

## 1. Goal

"Perfectly aligned" is taken to mean: the pointer goes where the user means, and the click lands on the target they were aiming at. That covers hand-to-screen gain, still-hand jitter, lag and overshoot, movement at the moment of the click, snapping, several monitors and display scaling, and agreement between what is shown and what Windows receives.

## 2. How Hand Mode works

```
camera -> hidden "hand" window (MediaPipe, 21 landmarks per frame)
       -> IPC hand_frame (numbers only, no image)
       -> pose + One Euro filter + pure engine (Rust)
       -> output thread (snap, safety gate, Windows input)
```

Files: `src-tauri/src/hand/{mod,engine,pose,gesture,filter,snap}.rs`, `frontend/src/hand/{main,payload}.ts`, `frontend/src/stage/HandOverlay.tsx`.

## 3. Research

### 3.1 Starting state (research 03)

Rust hand tests 94/94 and frontend hand tests 55/55 passed. No usable field data was on disk: the landmark trace was off and the metric lines never reached the log file.

| # | Finding | Evidence | State now |
|---|---|---|---|
| 1 | No low-speed precision: gain 2.4 even for a still hand | code, bench | fixed |
| 2 | Prediction lead overshoots every fast stop | code, bench (91.5 px) | removed by default |
| 3 | Engine clock was arrival time | code | fixed |
| 4 | A tilted palm locked the pointer and switched tabs | code, bench | fixed |
| 5 | Holding still to aim switches the pointer off | code, bench | **open** |
| 6 | Snapped click: cursor jumped back afterwards; preview does not snap | code | jump fixed; preview **open** |
| 7 | Safety and snap used the foreground window, not the point | code | fixed |
| 8 | Absolute moves mapped to the primary monitor only | library source (suspected) | changed, **untested on two monitors** |
| 9 | Slow cursor wander with a still hand | bench | halved |
| 10 | Click rewind works; gain was the real limit | bench | kept |
| 11 | The 12 s Alt release could be postponed for ever | code | fixed |
| 12 | A dead camera left the mode on | code | fixed |
| 13 | Esc is captured system-wide while armed | code | **open** (owner choice) |
| 14 | Duplicate function breaks a Linux build | code | removed (Linux not compiled) |
| 15 | Comments disagreed with the gestures in code | code | header fixed |

### 3.2 Open source and papers (research 04)

Decision: **do not clone a whole project into NEXUS.** The hand-mouse projects found are small Python programs; swapping would lose NEXUS's safety rules. **No third-party code was copied.** Project descriptions and paper findings come from repository metadata and search summaries; no project code was run and no paper was read in full.

| Source | Idea | Used? |
|---|---|---|
| 1€ filter (Casiez et al., 2012) | Smoothing that relaxes with speed | already in NEXUS; tuning still to do |
| PRISM (Frees et al., 2007) | Scaled movement at low speed, direct when fast | **yes, the precision gain** |
| Control-display gain studies; Windows pointer ballistics | Low gain at low speed helps small targets | **yes** |
| Heisenberg effect (Wolf et al., 2020) | The click itself moves the pointer | supports keeping the 150 ms rewind |
| Score-based selection (2026 preprint, VR) | Score targets across the pinch | later (A3) |
| NonMouse (Apache-2.0) | Hand resting on the desk | later trial (A5) |
| kinivi and PINTO0309 recognisers (Apache-2.0) | Small classifier on landmarks | later candidate (A1) |
| Project Gameface (Apache-2.0, archived) | Head pointer, per-user settings | later |
| GPL or unlicensed projects | — | **not to be copied** |

Studies done in VR or on wall displays do not transfer in numbers to a laptop webcam.

### 3.3 Synthetic bench

`scripts/hand-bench` compiles the real hand modules by path and drives the engine with generated hands. Run:

```powershell
cargo run --release --manifest-path scripts/hand-bench/Cargo.toml
```

Assumptions (not measured): common jitter 0.0012 of the frame width (correlation 0.6) plus 0.0015 per landmark; 30 or 15 frames per second; 35 to 75 ms from camera to engine; a simple simulated user for target selection.

Methods compared at 30 fps, 1920x1080:

| Method | Still jitter sd | Fast overshoot | Click error, 150 ms pause | 12 px target hit |
|---|---|---|---|---|
| A: before | 5.4 px | 91.5 px | 7.1 px | 45 % |
| B: capture clock only | 5.4 px | 74.4 px | 9.0 px | 45 % |
| C: no lead only | 4.6 px | 8.2 px | 3.2 px | 57 % |
| D: clock + no lead | 4.6 px | 8.5 px | 3.6 px | 60 % |
| **E: D + precision gain (chosen)** | **1.9 px** | **3.5 px** | **1.4 px** | **100 %** |
| F: E + freeze at pinch start | 1.9 px | 3.5 px | 2.0 px | 100 % |
| H: absolute mapping, box 0.5 | 3.8 px | 7.1 px | 3.2 px | 72 % |
| J: E + stronger filter | 1.6 px | 2.9 px | 1.0 px | 100 % (lag 120 ms on slow moves) |

Reading: the precision gain gives most of the benefit. F added nothing over the existing rewind. Absolute mapping was quickest on large targets and poor on small ones. J smooths more but adds lag.

## 4. Plan

From plan 198, with progress:

| Phase | Content | Progress |
|---|---|---|
| A0 Evidence first | logs to file, pointer trace, committed bench, fix test race | logs, extended trace, bench and race done; **replay mode and owner recording open** |
| A1 State-machine conflicts | tilted palm, hover switch-off, matching docs | tilted palm done; **hover open**; classifier comparison open |
| A2 Gain, lead, clock | precision curve, no lead, capture time | done; one speed slider, filter replay tuning and offset recovery open |
| A3 Click alignment | visible snap, feedback to engine, point-based safety | feedback and safety done; **visible snap, preview snap, score-based snap open** |
| A4 Monitors and scaling | virtual-desktop input, test matrix | input done; read-back log and live test open |
| A5 Live trial | tapping page, real hand, conditions | **not started** (tapping page not built) |
| A6 Hardening | camera loss, Alt timer, Esc, Linux, release gate | camera, Alt and Linux done; **Esc and release gate open** |

## 5. Implementation

Commit `27ab62f`.

### 5.1 Pointer feel (`hand/engine.rs`)

```rust
/// (slow-hand gain, acceleration, maximum lead). Both styles reach the same top gain (about 7.7).
const PRECISE: (f64, f64, f64) = (1.0, 6.7, 0.0);
const CLASSIC: (f64, f64, f64) = (2.4, 2.2, 0.04);
```

- `move_cursor`: `gain = base * sensitivity * (1 + accel * smoothstep(speed))`. Windows pointer speed still scales it. With "enhance pointer precision" off it uses the flat pair `flat_gain` 2.4 and `flat_accel` 0.55, as before.
- `Config.max_lead` bounds the prediction; 0 in the precise style.
- `set_classic(bool)` switches styles. `hand/mod.rs` reads `handClassicPointer` when the pointer is switched on.
- Setting added to `NexusSettings` (`commands.rs`, default off) and a "Classic Pointer Feel" switch in `HandModeSection.tsx` / `SettingsSidebarApp.tsx`.

**Behaviour change to expect:** a slow movement now covers much less screen (bench: 0.08 of the frame in 600 ms moved 171 px, before 431 px). Fine aiming improves; slow travel needs more hand movement.

### 5.2 Clock (`hand/mod.rs`)

`engine_time(arrival, age, last)` = arrival minus the frame's age (clamped to 1 s), always at least `last + 1`. Used by the filter, speed estimate and gesture timing. The 3 s stale-frame refusal is unchanged.

### 5.3 Tilted palm (`hand/pose.rs`)

The three-finger gesture now requires `pose(h) != Pose::Palm`, so a palm with a slightly bent little finger keeps pointing.

### 5.4 Click alignment and safety (`hand/mod.rs`, `browser_url.rs`)

- `root_window_at` / `guard_at`: the window under the click point is checked with the same protected and administrator rules (NEXUS's own windows are skipped). Applies to click, drag, scroll and voice "click here", in addition to the foreground check.
- Snapping runs only when the point is in the foreground window or one of NEXUS's.
- `adopt_snap` + `Engine::shift_cursor`: after a snapped click the engine cursor, its history and already queued moves shift to the real click point.

### 5.5 Several monitors (`hand/mod.rs`)

`move_cursor_to` uses `SendInput` with `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`. `virtual_abs` rounds up so Windows' rounding down lands on the same pixel. Other systems keep the previous library call.

### 5.6 Reliability

- `NO_FRAMES_EXIT` = 45 s without frames ends the mode.
- `frontend/src/hand/main.ts`: when the camera track ends, it reports `hand_error("the camera stopped")` and the mode ends at once.
- The 12 s Alt release is checked on every loop pass.
- `println!` changed to `tracing`, so `[HAND]` lines reach the log file.
- With `handTrace` on, each line also records arrival time, cursor, armed state, pose, pinch and decisions.
- Removed a duplicate Linux function; serialised two Focus Mode tests that share global state.

## 6. Verification

| Check | Result |
|---|---|
| Rust library | 3,749 passed, 1 failed, 48 skipped. The failure (`stt_groq` interim request) passed alone and is in code not changed here |
| Hand and Focus tests | 124/124 |
| Mutations (rule removed, a test must fail) | 6/6: tilted palm, lead, snap shift, queued moves, virtual-desktop rounding, capture clock |
| Frontend | type check; 1,320/1,320 tests (see the note below) |
| Gates | turn-end, hygiene, IPC, opacity, dead code, focus-report self-test passed |
| Isolated app on a hidden desktop | `scripts/test-isolated-app.mjs` 33/33 |
| Same, Chromium fake camera | Hand Mode started and stopped twice, model loaded on the GPU delegate, frames reached Rust, pointer never armed, setting survived a full Save, camera stop ended the mode |
| Release build (`custom-protocol,admin-brain`) | finished in 5 min 10 s |

Notes:

- Frontend and app builds included another session's then-uncommitted speech-pill edits. They are **not** part of this branch's commits.
- `frontend/src/settings-sidebar/hub/AlertsPage.test.tsx` fails between 00:00 and 01:00 local time (it expects "Today" for an alert one hour old). Not fixed here.
- A test copy started with `powershell -File scripts/run-isolated-test.ps1` died with `0xC0000142` before logging anything; running the script inside a PowerShell session that stays open worked (likely the hidden desktop closing too early).

## 7. Results (synthetic, not a camera)

| Measure | Before | Now |
|---|---|---|
| Still-hand jitter sd, 30 fps | 5.4 px | 1.9 px |
| Fast-stop overshoot | 91.5 px | 3.5 px |
| Click error, 150 ms pause, 30 fps | 7.1 px | 1.4 px |
| Click error, **no pause**, 30 fps | 6.1 px | **11.0 px (worse)** |
| Click error, no pause, 15 fps | 19.9 px | 12.0 px |
| 12 px target hit, 30 / 15 fps | 45 / 35 % | 100 / 98 % |
| Lag mid-way, fast move | 37 ms | **73 ms (worse)** |
| Tilted palm: gesture commands | 2 | 0 |

## 8. How to test with a real hand

1. Say "hand mode" and show three palms to switch the pointer on.
2. Aim at small buttons; pause briefly, then pinch.
3. In Command Hub, turn on **Classic Pointer Feel**, switch the pointer off and on, and compare.
4. Tilt your palm while pointing: no tab should change.
5. With a second monitor: cross to it and click.
6. Unplug or block the camera device: the mode should end.
7. Expect: an open palm held still for 1.5 s still switches the pointer off.

## 9. Open items and decisions

| Item | Needs |
|---|---|
| Hover switches the pointer off | owner's choice; suggestion: a fist held about 1.5 s instead |
| Show the snap target before the click, also in preview | work (A3) |
| Esc captured while armed | owner's choice |
| Gestures on by default | owner's choice |
| Tapping page and live trial (bright, dim on battery, 125 % scaling, second monitor) | work, then about 25 minutes of the owner's time |
| Pose classifier, filter tuning, score-based snapping | recorded traces first |

Acceptance numbers for the live trial are in plan 198.

## 10. Installation on the owner's machine (2026-12-01)

The installed app was a build from 2026-11-14.

| Step | Done |
|---|---|
| 1. Back up | app files (exe, symbols, DirectML, build record, resources), app data (284 files, with NEXUS closed) and the web view profile without caches, in `D:/nexus-backup-20261201` (about 397 MB, local only) |
| 2. Close | the one running NEXUS stopped |
| 3. Copy | the release build (built in a separate folder) copied to `src-tauri/target/release`, hash checked, build record rewritten (`7d0b7b8283fe8278`) |
| 4. Start and check | started through the `NEXUS` startup task; window stage ready after 1 s, no panic, process responding, settings file unchanged, local speech server healthy after fetching its model (it missed the 15 s readiness limit on this first start) |

Problems seen, **both also in the previous build's log**:

- No microphone: Windows shows the USB microphones as not connected, so the wake-word engine stopped after 30 attempts. Connect the microphone and restart NEXUS.
- Groq and Gemini keys reported missing, so cloud speech recognition is off.

**Roll back:** close NEXUS, copy `D:/nexus-backup-20261201/app/*` over `src-tauri/target/release`, and start it again. If saved data misbehaves, also restore `appdata` from the backup to `%APPDATA%/com.nexus.assistant`. The backup holds private data: delete it when no longer needed.

Hand Mode itself was **not** used on the installed app.
