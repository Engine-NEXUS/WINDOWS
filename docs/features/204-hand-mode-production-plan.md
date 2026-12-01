# 204 — Hand Mode to production level, above 4 stars (plan, 2026-11-28)

STATUS 2026-11-28: H0 (replay and metrics) and H1 (safety bugs) are built and tested offline, see `docs/changes/206-hand-mode-h0-replay-and-h1-safety.md`; H2 to H4 are not. Nothing has been run live. Sources: the scorecard (`docs/testing/scorecard-data.json`, `four-star-programme.md`, work card 34), the one logged live session (`nexus.old.log`, `[HAND]` lines), the code, and a read-only review by an Opus 5.5 advisor. Points marked **[checked]** were verified in the code by me after the review; the rest are the advisor's findings and need confirming when built.

## 1. Where it stands
Score **69.0% = 3.45 stars**: B 95, T 70, L 55, S 85, I 45 (weights B .20, T .20, L .30, S .15, I .15). Above 4 stars needs over **80%**. Gates: L ≥ 70, I ≥ 60. Scores rise only from evidence: a live run on a provenance-verified build with logs, or a measurement against a stated reference with uncertainty. Targets such as B 95 / T 80 / L 75 / S 90 / I 65 = 80.75% are a route, not a promise.

What the one logged session showed: camera 640x480@30, GPU delegate, hand seen 95–100% of the time, capture-to-pointer 17–32 ms, **processed frame rate 10–30 with up to 74 skipped frames**, 11 clicks, 2 drags, **0 scrolls**, one `monitors=1` session, on battery.

## 2. The biggest blocker
**The I axis has no reproducible measurement.** `handTrace` writes landmark traces to `hand_trace.jsonl` but nothing reads them back **[checked: no hand replay tool; `dev_tools` has wake_replay but none for hand]**, and the ledger has no Hand Mode line **[checked]**. Without a replay tool there is no false-click rate, jitter or latency number, so I cannot pass 60 and L stays an impression.

## 3. What is missing (ranked)

| # | Gap | Type | Moves |
|---|---|---|---|
| 1 | No trace replay or golden traces | missing measurement | I +15–20, T +5 |
| 2 | No live ledger line; scroll, right-click, gestures, multi-monitor never run | missing live proof | L +15–20 |
| 3 | If the camera stops mid-session (unplug, sleep, privacy switch, another app takes it) the session never ends and the wake word stays muted; the idle exit only runs when a frame arrives (advisor) | bug | S +3, L |
| 4 | Quitting NEXUS does not stop Hand Mode **[checked: the exit handler restores volume, keep-awake and Focus Mode but not Hand Mode]**; a drag held during exit or a crash can leave the left button down | bug | S +3 |
| 5 | One generic error ("camera or model not available") for permission denied, in use, no camera (advisor) | missing capability | S +2, L |
| 6 | Frames dropped while waiting for the round trip to Rust, and every frame broadcast to all windows (advisor, inference) | performance | I +3, L |
| 7 | No number for accidental or missed clicks | missing measurement | I |
| 8 | No stated latency/jitter reference | missing measurement | I |
| 9 | No password-field guard **[checked: only a test for a "1Password" window title]**; snapping could land a click in one | missing capability | S +2 |
| 10 | Battery, memory, idle CPU and Focus Mode before/during/after never measured | missing measurement | I +3 |
| 11 | Sleep, resume and lid close do not stop it (advisor) | missing capability | S, L |
| 12 | Docs and code disagree on arming (three palms vs palm-fist-palm-fist) | spec drift | S +2 |
| 13 | No first-run help or "how does hand mode work" | missing capability | L |
| 14 | Camera warm-up can trigger the "covered" notice (first stats line cam_fps 0.1) | minor bug | — |
| 15 | Takeover, camera-lost stop and exit release have no direct tests | missing test | T +5 |

## 4. Phases

**H0 — Measurement first (no camera needed to build).**
* `dev_tools/hand_replay.rs` (`nexus hand replay`): feed a `hand_trace.jsonl` through `Engine::step` with its timestamps; report clicks and drags per labelled segment, cursor jitter (px standard deviation while the hand is still), click-position error, frame rate p50/p95, with confidence intervals.
* Golden traces: record once (owner), commit small anonymised landmark-number files (no images) with expected outcomes; replay becomes a test.
* Define the metrics in a doc: false clicks per minute in a no-click segment; intended clicks that missed or landed more than 10 px away; latency and jitter against the previous build and the One Euro paper defaults.

**H1 — Safety and failure bugs (items 3, 4, 5, 9, 11, 14).**
* Camera lost: the watchdog stops the session after N seconds without frames and says why; the frontend ends the session on track end; wake word unmuted.
* Exit and suspend: stop Hand Mode, release any held button, restore priorities; a held-button marker file lets the next start release a button left down by a crash.
* Honest, specific errors: permission denied, camera in use, no camera.
* Password fields: refuse clicks when the element under the cursor reports a password.
* Ignore the "covered" signal for the first 3 s after the first frame.
* Each rule gets a pure helper and a test that fails when the rule is removed (mutation check).

**H2 — Smoothness (items 6, 10).**
* Stop awaiting the Rust round trip per frame; send the HUD state to the stage window only, at about 20 Hz.
* A resource sampler (working set, CPU, GPU use of NEXUS and the busiest other app, battery drain) for Hand Mode off, on and idle, and on and pointing; Focus Mode before/during/after.

**H3 — Spec and help (items 12, 13).** One source of truth for arming and disarming; a short first-run card and the voice command "how does hand mode work".

**H4 — Live proof and score update.** Run the owner protocol (section 5), score it offline with the replay tool, write `docs/testing/runs/<date>-hand-mode.log` plus a metrics JSON and a ledger line, then update `scorecard-data.json` and regenerate the work cards.

## 5. Owner protocol (needs your camera and hand)
On a provenance-verified build with `handTrace=true`, about 15 minutes with named segment markers: (a) still hand, no clicks, 60 s; (b) 20 clicks on a grid page with known coordinates; (c) 5 drags; (d) 10 scrolls; (e) 5 right-clicks; (f) tab and window gestures; (g) crossing to a second monitor if one is available. Then six failure cases: cover the lens, unplug the camera, start Teams with the camera, Esc, mouse takeover, a click into an admin window. Repeat on mains and on battery. Add a second session on another day or in different light as the held-out set, and, if possible, a second person's hand. Steps without a person (replay scoring, resource sampling scripts, all code) I can do.

## 6. What I can and cannot do
I can build H0–H3 and test them offline, and score recorded traces. I cannot move a hand, so L and the held-out I evidence need you. Not verified by anyone yet: pointing feel, real accidental-click rate, behaviour when the camera stops, sleep/resume and Teams, coordinates at 125/150 % or mixed-DPI monitors, memory and battery numbers.

## 7. Decisions for the owner
1. Order: H0 (replay and metrics) then H1 (safety bugs), as recommended? H1 could go first if you want the stuck-button and camera-lost risks closed before anything else.
2. Scope of "Hand Mode": pointer, clicks, drag, scroll and the tab/window gestures; desktop-switch gestures stay off by default until their threshold is checked live.
3. Can you give about 45 minutes across two sessions (one on mains, one on battery, one on another day) for the live protocol?
4. Is a second monitor available for the multi-monitor step?
