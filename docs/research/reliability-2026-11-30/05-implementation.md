# 05 — Implementation

Seven commits on `821c20b`. No frontend, script, server or CI file changed.

| Commit | Subject | Files (lines added / removed) |
|---|---|---|
| `23d1a9c` | Unload the offline command model when idle | `nlu_local.rs` 103/9, `ram_probe.rs` 194/0, `tts_network.rs` 8/1, `wakeword_oww.rs` 5/1, `lib.rs` 1/0, two documents |
| `4909df3` | Never report or repeat an unconfirmed send | `mcp_client.rs` 166/0, `flows/live.rs` 24/2, `orchestrator.rs` 13/4, `memcore/wa.rs` 1/1 |
| `1ea8c71` | Do not unload the offline voice under a sentence | `tts_kokoro.rs` 92/7, `tts_network.rs` 20/7, `tts.rs` 13/8 |
| `345e8b8` | Live flows off by default | `commands.rs` 16/1 |
| `52d1fd5` | Forget a lost Copilot hold | `hotkey.rs` 65/3, `wakeword_oww.rs` 9/0 |
| `99c784e` | Test server reads the whole request | `memcore/test_http.rs` 49/3 |
| `975a8b0` | Records | 3 documents |

Each commit was split by file or by block. The **final** tree was verified; the commits were not built one by one.

## `23d1a9c` Memory
* `wakeword_oww.rs`: `nlu_local::prewarm()` only when `!tts_network::is_network_up()`.
* `nlu_local.rs`: `LAST_USED_MS`; `should_unload_idle` (pure); `unload_if_idle` re-checks under `LOAD_LOCK`, clears the model and the load-once mark; `reload` goes through `after_update`:

```rust
fn after_update<T>(in_use: bool, load: impl FnOnce() -> Option<T>) -> Option<Option<T>> {
    in_use.then(load)
}
```

* `tts_network.rs`: the 60 s monitor calls `unload_if_idle(300 s)`.
* `ram_probe.rs`: walks NEXUS's process tree and logs working sets (an upper bound) and NEXUS's own commit.

## `4909df3` Unconfirmed sends
```rust
pub enum Delivery { Done, NotSent, Rejected, Unknown }
```

| Situation | Delivery |
|---|---|
| Success | Done |
| Blocked by NEXUS, breaker open, connection not made, request not built | NotSent |
| HTTP 4xx except 408; JSON-RPC error | Rejected |
| Send failed after connecting; HTTP 408 or 5xx; reply lost, unreadable or empty | Unknown |

* `McpCallResult::unconfirmed_write()` = failed, Unknown, and the tool needs confirmation (so reads are unaffected).
* `unconfirmed_reason(server)` gives the sentence without a final stop, so flows can place it inside "I finished N of M steps. Then: ...".
* `orchestrator.rs`: at the direct path (line 4452) and the confirmed path (line 11345) an unconfirmed change returns the sentence and is **not** stored; no connection card.
* `flows/live.rs`: step limit for a send 45 s; if it fires, the reason is the same unconfirmed sentence.
* **Not covered by this commit**: `spawn_ready_monitor` (line 4695). See the follow-up below.

## `1ea8c71` Offline voice
```rust
// tts.rs, simplified (module paths shortened)
crate::tts_network::mark_local_used();           // busy before the engine is touched
retry_if_unloaded(|| async move {
    ensure_loaded(engine).await?;
    mark_local_loaded();
    synthesize(engine, text, 1.0).await
}).await?
```

* `unload_if(slot, still_due, freed)`: takes the engine lock, asks `still_due` while holding it, frees, and runs `freed` before releasing.
* The monitor now only calls `tts::unload_local_if_due()`; the "unloaded" and recovery state change inside the lock (`mark_local_freed`).
* `retry_if_unloaded` repeats **once**, only for the `NOT_LOADED` error, with the same voice.
* Residual: when the network has been back long enough, the policy unloads even a just-used engine; the retry covers a hit between load and speech.

## `345e8b8` Flows default
One value changed in `NexusSettings::default()`, plus a test that reads all four places.

## `52d1fd5` Copilot lost release
```rust
// simplified (types shortened)
const STALE_HOLD_AFTER: Duration = Duration::from_millis(1500);
fn hold_is_stale(held, is_key_down, since_last_down) -> bool {
    held && is_key_down && since_last_down.is_some_and(|gap| gap > STALE_HOLD_AFTER)
}
```

* The hook records the time of every F23 key-down. If stale, it clears "held", posts `Lost`, then classifies the event as a new press.
* `drop_stale_call` forgets the call time, aborts the capture **only if it is still the held one** (`drop_open_hold` -> `drop_stuck_hold`), and tells the screen. Nothing from that audio is typed or run.
* Compiled only for the owner-laptop build, so the unused-code check stays clean elsewhere.
* Residual: if the 60 s cap ended the stale capture before the next press, whatever it captured was already handled; a second press within 1.5 s of the last key-down is still ignored.

## `99c784e` Test server
`read_request` reads to the end of the headers, then `Content-Length` body bytes (2 s read timeout per read), before the handler answers.

## Follow-up: the two retry gaps
Files: `orchestrator.rs`, `mcp_client.rs`, `flows/live.rs`, `flows/mod.rs`.

* `supersedes(old, server, tool, params)` (pure): same server and tool, the tool changes something, and the same recipient or the same message, compared as letters and digits only. A stored call with no recipient (an order) is replaced by any new call of that tool.
* `supersede_mcp_retry` drops the stored call. It runs in three places: when `dispatch_to_mcp` asks for approval, at the start of every `mcp_client::call_tool`, and when a flow asks for the yes before a send (`supersede_waiting_send`, using `FlowRun::waiting_inputs`).
* Reads are excluded so that the background message check, which calls the same function, cannot drop a stored read.
* `mcp_retry_line` words the monitor's result: connected, "check before asking again", or "the retry failed".
* Test hooks for the single retry slot sit at the end of `orchestrator.rs`, because several tests read that file only up to its first test item.
