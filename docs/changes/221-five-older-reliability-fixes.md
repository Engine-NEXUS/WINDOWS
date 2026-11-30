# 221 — Five older reliability fixes (2026-11-30)

Plan: [207](../features/207-older-reliability-issues-fix-plan.md). Causes were read in the source; apart from the random test failure, none had been reproduced live.

## Changed
| # | Before | Now |
|---|---|---|
| 1 | The offline voice could be freed between loading and speaking, and the sentence was lost | The line marks the engine busy first; the monitor decides again while holding the engine (`unload_if`); a line whose model vanished loads and tries once more, same voice |
| 2 | Any failed WhatsApp send read as "did not accept it", and the call could be stored and re-run when the bridge looked ready | A call result says what is known (`Delivery`: done, not sent, rejected, unknown). An unconfirmed change says "I couldn't confirm the message went, please check WhatsApp before asking again" and is **never stored for automatic retry**. The flow step now waits 45 s, longer than the request's 30 s |
| 3 | A new settings file turned live flows on; everything else assumed off | Off everywhere; a test pins that they agree. A stored `true` is kept |
| 4 | A Copilot release Windows never delivered left the key "held" and the next press did nothing | A key-down more than 1.5 s after the last one, while held, drops the old recording (nothing from it is typed or run) and calls NEXUS |
| 5 | A speech test failed at random: its local server read one 8 KB piece, answered and closed | The test server reads the whole request first (test code only) |

Item 2 applies to every confirmed change through the same call (for example orders), worded for that service.

## Verified (Windows, offline)
* Rust 3818 passed, 0 failed, 49 ignored (`custom-protocol,admin-brain`, one thread) plus the integration tests.
* Build checks: default, mock-wake, all targets, family, owner-laptop. Dead-code, IPC contract, repo hygiene, turn-end, window opacity, feature registry, work-card and readiness checks; both offline harnesses and the script tests.
* Each of ten new rules was broken once (in one build) and its test failed.
* The previously random speech test ran 40 times with no failure.
* Seen once in a parallel run, not changed here: the two `google::auth` tests share an environment variable and can disturb each other (CI runs one thread).

## Not verified, and limits
* Nothing was run live. Needed: a WhatsApp send to a test contact with the bridge stopped, and one with it slow; the Copilot key held across a screen lock; a 10 s normal hold.
* Item 2 cannot know whether a server error happened before or after the work, so it treats it as unknown.
* Item 4 assumes a held key repeats about once a second or faster, or not at all.
* A bridge that answers "success" but reports a failure inside the result is read as before.

## Follow-up: two gaps in item 2 (2026-11-30)
The background retry could still send a repeated message twice, and called an unconfirmed retry "failed". Now a newer attempt of the same act drops the stored retry, and an unconfirmed retry says to check first. 3824 and 3813 Rust tests passed, ten rules broken once each and caught; not run live. Detail: [reliability record 06](../research/reliability-2026-11-30/06-testing-and-open-issues.md#the-two-retry-gaps-found-while-writing-this-record).
