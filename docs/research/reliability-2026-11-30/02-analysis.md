# 02 — Analysis

Each issue: symptom, mechanism, conditions, impact, evidence. Line numbers are at `975a8b0`.

## A. A send with no answer reported as not sent
**Symptom.** "WhatsApp did not accept it" although the message may have arrived; repeating it sends a second copy.

**Mechanism (before).**
1. `mcp_client::call_tool_inner` returned one shape for every failure: `ok: false` plus text.
2. Callers could not tell a refused connection from a request that timed out after leaving.
3. The flow step (`flows/live.rs`) turned any failure into a refusal sentence.
4. The confirmed-send path stored the call for automatic retry on **any** failure, and opened a connection card whose monitor replays the stored call when the server looks ready.

**Why the timing made it worse.** The flow's step limit (30 s, added shortly before) equalled the request's own 30 s timeout, so either could report first. A 30 s request timeout already existed, so the risk is older than that step limit.

**Impact.** A message to another person sent twice. Highest of the five.

**Evidence.** Code. Not reproduced live.

**Related.** The replay monitor (`spawn_ready_monitor`, line 4695) had two gaps at `975a8b0`, fixed afterwards: see [06](06-testing-and-open-issues.md#the-two-retry-gaps-found-while-writing-this-record).

## B. A spoken sentence lost when the offline voice was unloaded
**Mechanism (before).** `tts::synthesize_local` took the engine lock three separate times: load, mark used, synthesise. The network monitor decided "idle" from the last-use time, spawned an unload, and marked the engine unloaded from its own thread without the lock.

```text
speaking thread                    monitor thread
ensure_loaded()  (already loaded,
                  use time old)
                                   idle >= limit -> unload
mark_local_loaded()
                                   unload frees the model
synthesize() -> "engine not loaded"
```

**Conditions.** Offline speech right at the idle limit, or after the network has been back for the grace period.

**Impact.** One silent sentence. By the project rule a failure never switches voice, so nothing replaces it.

**Evidence.** Code. **Inference** on how often: rare; never observed.

## C. Live flows default disagreeing with itself
| Where | Value before |
|---|---|
| Field default when the key is missing (`#[serde(default)]`) | off |
| Run-time read, `flag(app, "flowsLive", false)` | off |
| Command Hub default | off |
| `NexusSettings::default()` (a new settings file) | **on** |

**Effect.** On a new installation, saving settings stored "on", so multi-step workflows would run for real without anyone switching them on. An existing file without the key still read as off. The change that set "on" came from other work shortly before; the project notes record "off".

**Evidence.** Code.

## D. Copilot key stuck after a lost release
**Mechanism.** The hook keeps a "held" flag between the key-down and key-up it takes over. If the key-up is never delivered, the flag stays set, the next key-down is classified as auto-repeat and swallowed, and NEXUS does nothing. A hold capture left open ends only at its 60 s cap.

**Conditions.** **Assumption**: events lost while another desktop (lock screen) has input. Not documented and not reproduced.

**Relation to an earlier fix.** A release with Ctrl or Alt held was previously ignored too; that was fixed before this batch (record 218).

**Impact.** One lost press; possibly up to 60 s of unwanted recording.

## E. A speech test failing at random
**Symptom.** `stt_groq::tests::an_interim_request_reports_a_rate_limit_and_a_bad_key_in_plain_words` failed in several local runs, including 1 of 5 runs on its own, with a send error where an HTTP status was expected.

**Cause.** `memcore/test_http.rs` read once into 8 KB, replied, dropped the socket. See [research, section 6](01-research.md#6-why-the-speech-test-failed-at-random).

**Impact.** CI could fail with nothing wrong in the product.

## F. The memory changes (other work, reviewed)
**Goal.** Lower memory use.

**Kept after review.**
* Preload the offline command model only while the network flag says offline.
* Unload it after 5 idle minutes; reload on demand.
* Log a `[RAM]` line when a model is unloaded.

**Found and fixed in what was kept.** A model update (`nlu_local::reload`) loaded a model without recording a use, so a model nobody had used could never be unloaded.

**Trade-off that remains.** The network flag is cached and starts optimistic. The first offline turn after an online stretch may not be preloaded and then pays the load during the turn (0.3 to 0.7 s according to the code comment; not measured).

Findings that led to reverts are in [03](03-review-of-ram-changes.md).
