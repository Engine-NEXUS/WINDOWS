# 207 — Fix plan: five older reliability issues (2026-11-30)

Status: **plan only, nothing built.** Causes below were read in the source at `821c20b` plus the uncommitted fixes of record 219. None was reproduced live; item 5 has been seen failing in test runs.

## Summary
| # | Issue | What the user sees | Size | Order |
|---|---|---|---|---|
| 1 | Offline voice unloaded while about to speak | A sentence is silent (offline only, rare) | Small | 2 |
| 2 | WhatsApp send with no reply reported as not sent | "Did not accept it", a retry may send twice | Medium | 1 |
| 3 | Live flows default disagrees with itself | A new settings file runs flows for real | Tiny | 3 |
| 4 | Copilot key stays "held" if Windows never delivers the release | Next press does nothing | Small | 4 |
| 5 | Intermittent speech test (local mock server) | CI fails at random | Small | 5 |

Order is by harm: 2 acts on other people, 1 loses speech, 3 can run actions unasked.

## 1. Offline voice unload race
**Cause.** `tts.rs::synthesize_local` calls `ensure_loaded`, then `mark_local_loaded`, then `synthesize`, each taking the engine lock separately. The network monitor (`tts_network.rs`) decides "idle" from the last-use time, spawns `unload`, and marks it unloaded without that lock. An unload that lands between the steps makes `synthesize` return "engine not loaded", and the line is lost.

**Fix.**
1. Record the use **before** `ensure_loaded`, so the monitor sees the engine as busy.
2. Make the unload decide again **while holding the engine lock** (`unload_if(still_due)`), and mark it unloaded there, not on the monitor thread.
3. If `synthesize` still finds no engine, load and try once more. Never switch to another voice.

**Tests.** A pure test that an unload is refused after a newer use; a test with a stand-in engine that unloads between load and synthesis. Break each rule once.

## 2. WhatsApp: "no reply" is not "not sent"
**Cause.** `mcp_client::call_tool_inner` returns one error text for every failure. `flows/live.rs` turns any of them into "WhatsApp did not accept it". A request that timed out after reaching the bridge may have been sent. The 30-second step timeout added today equals the request's own 30 seconds, so it can also cut in first.

**Fix.**
1. The call result says what is known: **not sent** (could not connect, refused by NEXUS, breaker open), **rejected** (the server answered with an error), or **unknown** (timed out or the reply was lost after sending, and server errors).
2. For an unknown result on a send, say: "I couldn't confirm the message went, sir. Please check WhatsApp before asking again." Never retry by itself.
3. Use the same wording on the single-command send (`orchestrator_mcp_confirm`), which shares the call.
4. Give the flow step a longer limit than the request (45 s) so the request reports first; if the step limit does fire on a send, treat it as unknown.

**Tests.** A local stand-in bridge: refuses the connection; answers an error; accepts and never replies; replies late. Each must give the right line, with exactly one request.

## 3. Live flows default
**Cause.** `NexusSettings::default()` now sets `flows_live: true`; the field's own default, the runtime read (`flows/live.rs`) and the Command Hub all use **off**, and the project notes record off.

**Fix (recommended).** Set the default back to off, and add a test that the three defaults agree. **Owner decision:** if you want flows on for new installs instead, change the runtime read and the Hub default to on in the same commit.

An existing settings file that already stored `true` keeps it.

## 4. Copilot key missed release
**Cause.** The hook remembers "held" until it sees the release. If Windows never delivers it (for example the screen locks mid-hold), the next press is treated as a repeat and ignored.

**Fix.** Remember the time of the last key-down. A key-down arriving more than **1.5 s** after it, while "held", is a new press: first drop the stale recording (type nothing from it), then call NEXUS. Auto-repeat comes at most about 1 s apart, so a real hold is unaffected.

**Tests.** Pure decision tests: repeat within the limit is ignored; a press after it starts afresh; disabled or Ctrl/Alt still passes through.
**Live check.** Hold the key, lock with the screen still held, unlock, press once. Hold for 10 s normally.

## 5. Intermittent speech test
**Cause.** `memcore/test_http.rs` reads the request **once** (up to 8 KB), replies and closes. If part of the upload has not arrived, closing resets the connection and the client reports a send error instead of the status.

**Fix.** Read the headers, then the full `Content-Length`, before replying. Test code only.

**Tests.** A request body larger than one read, sent in two parts; run the failing test 30 times with no failure.

## Delivery
* One commit per item, on a branch after the record 219 changes are committed, so each can be reverted alone.
* After each: the focused tests. At the end: the full CI steps locally (as in records 219), then push.
* Live checks (items 2 and 4) need you; item 2 uses a test contact only.

## Not in this plan
Older items that need their own work or a decision: the two voice models now defaulting to **on**; the unreviewed audio changes; typing into web-page boxes in Brave; the crash at Windows sign-out; the dependency alerts GitHub reports on `main`.
