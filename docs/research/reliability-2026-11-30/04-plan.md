# 04 — Plan

## Goals
1. Never send something twice, and never claim an outcome NEXUS does not know.
2. Never lose a spoken sentence to housekeeping.
3. Nothing acts for real unless the owner switched it on.
4. A hardware quirk must not leave the app stuck.
5. A red CI run should mean a real problem.

## Constraints from the project
* A failed voice line never switches to another voice.
* Live flows are off by default.
* The Copilot key is for the owner's laptop only; every other laptop uses Ctrl+Space.
* New unused code, uncalled commands and unlisted settings fail CI.

## Order, by harm
| Step | Issue | Why this position |
|---|---|---|
| 1 | Unconfirmed send (A) | Affects another person |
| 2 | Voice unload race (B) | Loses speech |
| 3 | Flows default (C) | Can act unasked on new installs |
| 4 | Copilot lost release (D) | Local annoyance |
| 5 | Random test (E) | Developer annoyance. Done first in practice, because the send tests need a trustworthy local server |

## Options considered
| Issue | Chosen | Rejected, and why |
|---|---|---|
| A | A `Delivery` field on every call result | Matching error text: breaks silently when a library changes its wording |
| A | Treat server errors as unknown | Treating them as refused: a server can fail after doing the work |
| B | Decide again while holding the engine lock, plus one retry | One long lock across load and synthesis: blocks voice changes and unloads for a whole sentence. Retry alone: leaves the monitor marking state without the lock |
| C | Off everywhere | On everywhere: contradicts the recorded decision; offered to the owner as an alternative |
| D | Time since the last key-down | Asking Windows whether the key is down: swallowed keys are not reliably reflected. Lock-screen notifications: more code for one cause only |
| E | Read the full request | Sleeping before close: still a race |

## Where the work differed from plan 207
| Plan said | What happened |
|---|---|
| Order 2, 1, 3, 4, 5 | The test server was fixed first |
| One commit per item on a new branch | One commit per item, on the existing pull-request branch, after the memory commit |
| Items verified one by one | Verified together, then each new rule broken once |
| Same wording on the single-command send | Done at the two places named. A third caller, the replay monitor, was **missed** |
| Live checks | Not done |

## The two gaps in the send fix
| Step | State |
|---|---|
| Drop a stored retry of the same act before any new attempt | Done in the follow-up commit. Narrower than first planned: only the same recipient or message, and only changes |
| Monitor says the "please check" sentence for an unconfirmed retry | Done in the follow-up commit |
| Behaviour tests instead of only source text | Done for the rules, the repeated call and the flow. The confirmation gate and the monitor are still checked by source text |
| Do not replay an old **send**, or ask first | Open. Owner decision: a message agreed to nine minutes ago may no longer be wanted |

## After that
* Live checks listed in [06](06-testing-and-open-issues.md#live-checks).
* Measure memory before and after with the `[RAM]` line, then decide whether any further saving is worth its cost.
* Decide: the two voice models defaulting to on; review of the earlier audio changes.
* Update the pull request description, which still lists the two fixed risks as open.
