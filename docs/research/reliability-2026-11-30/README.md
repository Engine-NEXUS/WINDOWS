# Reliability work of 2026-11-30: RAM review and five older fixes

Deep record of the work in commits `23d1a9c` to `975a8b0` on `feat/orb-dodge` (pull request 92), on top of `821c20b`.

## Read in this order
| File | What it answers |
|---|---|
| [01-research.md](01-research.md) | Which outside facts the fixes depend on, with sources |
| [02-analysis.md](02-analysis.md) | What was wrong, how it happens in the code, how sure we are |
| [03-review-of-ram-changes.md](03-review-of-ram-changes.md) | The review of another tool's memory changes, finding by finding |
| [04-plan.md](04-plan.md) | What was planned, what changed on the way, what comes next |
| [05-implementation.md](05-implementation.md) | What each commit does and why it is built that way |
| [06-testing-and-open-issues.md](06-testing-and-open-issues.md) | What was tested, what was not, live checks, open defects |

Short records: [219](../../changes/219-ram-optimization-and-process-probe.md), [221](../../changes/221-five-older-reliability-fixes.md), plan [207](../../features/207-older-reliability-issues-fix-plan.md).

## Status at a glance
| Work | State |
|---|---|
| RAM changes (after review) | Committed. No memory saving measured live |
| WhatsApp unconfirmed send | Committed; two gaps found afterwards, fixed by a follow-up commit (below) |
| Fix for the two retry gaps | Follow-up commit; all offline checks passed, **not run live** |
| Offline voice unload race | Committed, offline tests only |
| Live flows default | Committed, offline tests only |
| Copilot lost release | Committed, offline tests only |
| Random speech test failure | Committed; 40 repeats without failure |
| Built into the running app | No |

## Read this before relying on the WhatsApp fix
Commit `975a8b0`, and any build or branch without the follow-up commit, has two gaps in the automatic retry that runs after a connection comes back:

1. A stored retry from an earlier failed send is **not cleared** when you send the same message again, so the background monitor can send it a second time.
2. When that monitor's own retry gets no clear answer, it says the retry **failed**, which invites sending it again.

Both were found by reading the code and never reproduced. The follow-up commit fixes them: see [06](06-testing-and-open-issues.md#the-two-retry-gaps-found-while-writing-this-record). One narrow limit remains: if you send again while the monitor's own retry is already in flight (up to 30 s), both can go.

## Evidence labels used in these files
* **Code**: read in the source at the commit named.
* **Test**: shown by an automated test that was run.
* **Doc**: stated by an official external page.
* **Inference**: reasoned, not shown. Treat as a hypothesis.
* **Live**: observed in the running app. Almost nothing here is.
