# 03 — Review of the memory changes

The changes were written by another coding tool in the shared working folder. Reviewed on 2026-11-30 by a separate Opus 5.5 reviewer (read-only), then cross-checked in the code and by building and testing.

## Test state of the changes as received
* Compiled. Owner-laptop library tests: 3794 passed, 1 failed (the random speech test, issue E).
* Dead-code, turn-end, window opacity, feature registry and repo hygiene checks passed.
* **IPC contract check failed**: a registered command had no caller, so CI would have failed.

## Findings and what was done
| # | Severity | Finding | Cross-check | Outcome |
|---|---|---|---|---|
| 1 | Blocker | `get_process_ram` registered, never called; new module file not yet tracked | Check run: failed | Command removed; module committed |
| 2 | Major | Low-memory target applied to every dynamic window except the hand camera, including windows in use | Code confirmed. Documentation later confirmed ([research 1](01-research.md#1-webview2-low-memory-target)) | Reverted. Only the windows that had it before keep it |
| 3 | Major | Offline voice unload shortened from 10 to 3 and 5 minutes, against the recorded keep-warm plan | Code confirmed | Reverted to 10 minutes |
| 4 | Minor to major | Online turns on older screen-side paths would load the command model during the turn | The code allows it, but those paths are **not reached** by transcripts with words. The first cross-check confirmed the code and missed reachability; corrected before fixing | No change |
| 5 | Minor | A model update loaded a model that then never unloaded | Code confirmed | Fixed (`after_update`, `reload`) |
| 6 | Minor | Stale "10 minutes" text; "unloaded" logged before the unload ran | Code confirmed | Timings restored; log moved after the unload |
| 7 | Minor | RAM total counts shared memory once per process; commit fell back to working set | Reviewer's reading | Labelled an upper bound; unreadable commit is 0 |
| 8 | Minor, older | A sentence could be lost if the voice unloaded mid-reply | Reviewer's reading; confirmed later | Fixed separately (issue B) |
| 9 | Improvement | Tests covered only a pure condition; no change record | Code confirmed | Two tests added; record 219 rewritten |

## Reviewer's checks that found nothing wrong
* No deadlock between the idle unload and a load (same lock order).
* A parse already running keeps its own reference and is not affected by an unload.
* A model reloads correctly after being unloaded (later also covered by a test).
* The hand camera window was correctly excluded in the original change.

## Not established by either review
* Any actual memory saving.
* Any actual stutter from the low-memory target.
* The performance numbers quoted in code comments.

## Note on a related document
A second document from the same work (record 220, the Copilot key design) is **not committed**: it contains details that identify the machine, and the repository is public.
