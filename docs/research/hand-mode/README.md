# Hand Mode: where everything is

Start here. Hand Mode uses the camera as a pointer.

## Current state (2026-12-01)

| Item | State |
|---|---|
| Alignment work, first phases | in source on branch `feat/hand-mode-alignment`, installed on the owner's machine |
| Tests | automated and synthetic only, plus a fake-camera smoke test ([details](05-alignment-research-plan-and-implementation.md#6-verification)) |
| Real camera and hand | **not used yet** since these changes |
| Production ready | **no** |
| Switch the pointer on | show an open palm three times, each within 3 s of the last |
| Switch it off | hold an open palm still for 1.5 s (also happens while aiming: open problem) |
| Old pointer feel | "Classic Pointer Feel" in Command Hub; applies the next time the pointer is switched on |

Older documents describe a palm and fist sequence for switching on. That is out of date.

## To do next

### Owner

| # | Action | Why |
|---|---|---|
| 1 | Connect the USB microphone, then restart NEXUS | Windows showed it as not connected; wake-word listening gave up after 60 s |
| 2 | Add the Groq and Gemini keys again in Settings | reported missing: no cloud speech recognition or screen vision |
| 3 | Try Hand Mode with a real hand ([steps](05-alignment-research-plan-and-implementation.md#8-how-to-test-with-a-real-hand)) | nothing proves the new feel yet |
| 4 | Choose how the pointer switches off | suggestion: a fist held about 1.5 s |
| 5 | Delete `D:/nexus-backup-20261201` once satisfied | it holds private data |

Items 1 and 2 also appear in the previous build's log, so the new build did not cause them.

### Development

- Open phases and decisions: [research 05, section 9](05-alignment-research-plan-and-implementation.md#9-open-items-and-decisions).
- Two comments in `src-tauri/src/hand/engine.rs` still describe the old palm and fist sequence.

## Found along the way (not Hand Mode)

| Finding | Detail | State |
|---|---|---|
| Speech-pill edits not on the branch | the installed app includes another session's uncommitted changes; a build from the branch alone differs | that session's to commit |
| Time-dependent test | `frontend/src/settings-sidebar/hub/AlertsPage.test.tsx` fails between 00:00 and 01:00 local time | open |
| Contributor commands | `node nexus.mjs build` and `start` make a separate copy with its own data and keys; they do not update the installed app | by design |
| Dependency alerts | GitHub reported vulnerabilities on the default branch during the push; see the repository's Security tab | not investigated |

## Documents

Newest first. "History" means it records what was true then.

| Document | Holds | Kind |
|---|---|---|
| [Research 05](05-alignment-research-plan-and-implementation.md) | the alignment work end to end: research, plan, code, tests, install, rollback | current |
| [Change 210](../../changes/210-hand-mode-pointer-alignment-first-phases.md) | short change record | current |
| [Plan 198](../../features/198-hand-mode-alignment-production-plan.md) | alignment phases, gates, live trial protocol | active plan |
| [Research 04](04-open-source-and-papers-2026-11-30.md) | open-source projects, licences, papers | reference |
| [Research 03](03-alignment-audit-and-synthetic-bench-2026-11-29.md) | code audit and synthetic bench | history |
| [Change 161](../../changes/161-focus-mode-hand-mode-background-gating.md) | Focus Mode while Hand Mode runs | history |
| [Plan 150](../../features/150-hand-mode-production-refactor-implementation-plan.md) and [research 02](02-production-refactor-research-2026-10-21.md) | lifecycle, latency and release safety; narrowed by plan 198 | plan, partly done |
| [Compendium 118](../../features/118-hand-mode-master-compendium.md) | the record up to field test 4 | history |
| [117](../../features/117-cross-os-screen-adaptation-and-intent-plan.md) | spoken intent, screens, other systems | history |
| [116](../../features/116-hand-gestures-window-and-tab-switching-plan.md), [change 128](../../changes/128-hand-gestures-and-field-test-4.md) | window and tab gestures | history |
| [115](../../features/115-camera-hand-mouse-plan.md), [change 127](../../changes/127-hand-mode-camera-pointer-p0-p2.md) | the first hand-mouse plan and build | history |
| [Change 129](../../changes/129-hand-mode-voice-isolation-and-idle-exit-timer.md) | voice isolation and idle exit | history |
| [114](../../features/114-camera-attention-and-hand-gestures-plan.md), [research 01](01-camera-attention-hand-pointer-and-gestures-research.md) | early camera and gesture research | history |

Code: `src-tauri/src/hand/`, `frontend/src/hand/`, `frontend/src/stage/HandOverlay.tsx`. Bench: `scripts/hand-bench/`.
