# 06 — Testing, live checks and open issues

All runs: Windows, offline, 2026-11-30.

## Final results (source of `975a8b0`)
| Check | Result |
|---|---|
| Rust, `custom-protocol,admin-brain`, one thread | 3818 passed, 0 failed, 49 ignored; integration tests passed |
| Rust, owner-laptop library tests, parallel | 3807 passed in 2 of 3 runs; one run had 1 failure in `google::auth` (below) |
| Build checks | default, mock-wake, all targets, family, owner-laptop: passed |
| Repository checks | dead-code, IPC contract, repo hygiene, turn-end, window opacity, feature registry, work cards, readiness: passed |
| Offline harnesses and script tests | passed |
| Random speech test, 40 repeats | 0 failures |
| Frontend tests | not rerun: no frontend file changed in these commits |
| CI on GitHub | not read after the push |

## New tests
| Issue | Test | Kind |
|---|---|---|
| A | A local stand-in bridge: refused, HTTP 400, RPC error, 500, bad JSON, empty reply, hang-up, success; exactly one request each | Behaviour |
| A | A lost reply to a read is not an unconfirmed change | Behaviour (pure) |
| A | Both storing places check delivery first | **Source text** |
| A | The step limit is longer than the request's, and its message | Behaviour (pure) |
| B | A busy engine is not freed; one retry only, only for that error | Behaviour (stand-ins) |
| B | The speaking and monitor code use the guarded paths | **Source text** |
| C | All four defaults agree | Behaviour and source text |
| D | Which key-downs count as stale | Behaviour (pure) |
| D | The hook applies the rule before deciding | **Source text** |
| E | A request sent in two pieces is read whole, connection closed cleanly | Behaviour |
| F | An update loads only a model in use; unload then load again | Behaviour (second uses the real model if present) |

**Limit of source-text tests.** They fail if the code is removed or renamed, but do not execute it. The affected paths need the running app or special hardware. This is how the third caller in issue A went unnoticed: the test counted the two places that store a retry and never looked at the place that replays one.

## Break checks
Ten rules were each broken once, in a single build, and the matching test failed in every case: test server read; "never connected"; the retry guard; the send step limit; the busy-engine refusal; the one retry; marking busy; flows default; the stale-hold rule; the hook applying it. Two more were broken earlier for the memory change (load-once mark; update always loads) and were caught.

## Not verified
Nothing in this batch has run in the app. No WhatsApp send, no offline speech, no Copilot lock test, no memory measurement.

## The two retry gaps found while writing this record
Both concern `spawn_ready_monitor` (`orchestrator.rs`), which after a failed call polls the server for up to about 10 minutes and, when it looks ready and nothing else is running, **replays the stored call**. The behaviour existed before this batch; commit `975a8b0` does not close it. Both were found by reading the code and never reproduced.

| # | At `975a8b0` | After the follow-up commit |
|---|---|---|
| 1 | A failed send is stored; saying it again sends or tries it, but the stored copy stays and the monitor can send it too | A change put up for approval, and every call, first drops a stored retry of the same act: same server and tool, and the same recipient or the same message. A stored order is replaced by any new order of that kind. Reads are left alone |
| 2 | An unconfirmed retry is announced as "the retry failed" | It says to check the service before asking again |

### Checks of the fix (Windows, offline)
| Check | Result |
|---|---|
| Rust, `custom-protocol,admin-brain`, one thread | 3824 passed, 0 failed, 49 ignored; integration tests passed |
| Rust, owner-laptop library tests, parallel | 3813 passed, 0 failed, 49 ignored |
| Build checks: default, mock-wake, all targets, family | passed |
| Frontend type check, build, tests; repository checks; dead-code check | passed |
| Offline harnesses, script tests, agent-watch break script | passed |

Six new tests: which attempts replace a stored one; the monitor's sentence; the wiring (source text); a repeated call against a local stand-in bridge; a flow asking for the yes; the details a flow hands over. Ten rules were each broken once, in three builds, and the named test failed every time; the sources were restored byte for byte.

One earlier parallel run of these changes failed only `a_click_on_the_bar_still_reaches_the_agent_through_the_same_door` (webhook test); it passed 5 of 5 alone and in the runs above.

### Limits
* Not run live.
* If you send again while the monitor's own retry is already in flight (up to 30 s), both can go.
* A different wording sent to the same person by another route that names them differently (name on one, number on the other) is not recognised as the same act.
* The monitor still replays a send agreed up to about 10 minutes earlier. Owner decision.

## Other open issues
| Issue | Note |
|---|---|
| A bridge reporting failure inside a "successful" result is read as success | Older behaviour |
| A server's JSON-RPC error is treated as refused, though the work might have happened first | Choice; revisit with the real bridge |
| `google::auth` tests share an environment variable and can fail each other in parallel | CI runs one thread |
| First offline turn may not preload the command model | Trade-off of the memory change |
| Two voice models default to on | Owner decision |
| Earlier audio changes unreviewed | From other work |
| Text boxes on some web pages not detected; crash at Windows sign-out | Older, untouched |
| Dependency alerts on `main` reported by GitHub | Untouched |
| Pull request description lists the two fixed risks as open | Needs an update |

## Live checks
| # | Steps | Expected |
|---|---|---|
| 1 | Stop the WhatsApp bridge; send to a **test contact** | "Not reachable"; nothing sent |
| 2 | Start the bridge within the monitor's time and do **not** repeat the command | One message arrives |
| 3 | Caution until the retry fix is built into the running app: after a send fails, do not repeat it to a real contact for 10 minutes | Avoids a possible double send |
| 3a | With the fix built: stop the bridge, send to a test contact, start the bridge and repeat the command at once | Exactly one message arrives |
| 4 | Hold the Copilot key 10 s and release | Normal hold behaviour |
| 5 | Hold it, lock the screen, release, unlock, press once | NEXUS responds; nothing typed from the old hold |
| 6 | Go offline, wait past 10 idle minutes, ask something | The reply is spoken in the offline voice |
| 7 | Watch the log for `[RAM]` lines after unloads | Numbers to compare before and after |
