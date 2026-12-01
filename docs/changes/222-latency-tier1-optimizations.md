# 222 — Latency Tier 1 optimizations: zero silent barge wait, warm pools & cached settings (2026-12-01)

Implements Tier 1 (`1A`–`1F`) of the end-to-end latency roadmap without altering functionality, safety gates, or adding RAM overhead.

---

## Summary of Changes

| Item | Change | Target File(s) | Effect |
|---|---|---|---|
| **1A** | Increased `ACK_DELAY_MS` from `600 ms` to `800 ms` and moved `store.addAssistantMessage(ackText)` inside `deferredAck.schedule(...)` | [ackDefer.ts](../../frontend/src/net/ackDefer.ts), [orchestrator.ts](../../frontend/src/net/orchestrator.ts) | Fast streamed/routed answers beat the stock ack before it starts speaking (`ACK_PLAY_MS = 1100 ms`), and cancelled acks never clutter transcript history |
| **1B** | Pruned retired `"qwen/qwen3-32b"` from `GROQ_MODELS`. Streamed answers stay **off** by default (`"streamAnswers": true` turns them on); see below | [commands.rs](../../src-tauri/src/commands.rs), [router.rs](../../src-tauri/src/router.rs) | Removes 404 health-probe warnings |
| **1C** | Added `orchestrator::barge_drain_ms(was_speaking)`; `wakeword_oww.rs` only sleeps `BARGE_DAC_DRAIN_MS` (`250 ms`) when cutting active playback | [orchestrator.rs](../../src-tauri/src/orchestrator.rs), [wakeword_oww.rs](../../src-tauri/src/wakeword_oww.rs) | Eliminates `250 ms` idle neural-wake delay while preserving echo drain on true TTS barge-in |
| **1D** | Added non-blocking rate-limited `stt::prewarm(&app)`; called `wake_cue::prewarm()`, `router::warm_on_wake()`, and `stt::prewarm()` on both hotkey/Copilot and neural wakes; added shared `orchestrator::worker_client()` singleton | [stt.rs](../../src-tauri/src/stt.rs), [hotkey.rs](../../src-tauri/src/hotkey.rs), [wakeword_oww.rs](../../src-tauri/src/wakeword_oww.rs), [orchestrator.rs](../../src-tauri/src/orchestrator.rs) | Eliminates cold TLS handshakes on hotkey/Copilot wakes, Groq STT uploads, and Worker fallback calls |
| **1E** | Removed hardcoded `120 ms` compositor sleep in `wsBridge.ts` `result` handler; replaced dynamic `@tauri-apps/api/*` imports in `ttsPlayer.ts` with static imports and ran `isMeetingActive()` + `getSavedSettings()` concurrently via `Promise.all` | [wsBridge.ts](../../frontend/src/net/wsBridge.ts), [ttsPlayer.ts](../../frontend/src/audio/ttsPlayer.ts) | Cuts sequential frontend IPC hops before `speak_text` without changing barge-in/generation safety |
| **1F** | Added `SETTINGS_JSON_CACHE` (`CachedSettingsDoc` validated via `(path, modified, len)` and invalidated by `invalidate_settings_cache()` on every write) shared across per-turn readers in `commands.rs` | [commands.rs](../../src-tauri/src/commands.rs) | Eliminates repeated disk reads and `serde_json` parses on hot-path turn flags (preserves `read_speaker_verification` fail-closed reader) |

---

## Streamed answers kept off (owner decision, 2026-12-02)

This change first turned `streamAnswers` on by default. The recorded rule is to keep it off until a live speed test passes ([202](202-duplex-c0-barge-counters-c1-streamed-answers.md)), and that test has not been run, so the default stays off. The test figures below are from before this edit.

## Verification

| Check | Command | Observed Result |
|---|---|---|
| TypeScript check | `a:\NEXUS\NEXUS\frontend\node_modules\.bin\tsc.cmd -p a:\NEXUS\NEXUS\frontend\tsconfig.json --noEmit` | **Passed (0 errors)** |
| Frontend Vitest suite | `npm.cmd --prefix a:\NEXUS\NEXUS\frontend run test` | **136 test files passed, 1394 tests passed** |
| Script & provenance unit tests | `node --test a:\NEXUS\NEXUS\scripts\contributor-cli.test.mjs a:\NEXUS\NEXUS\scripts\contributor-contract.test.mjs a:\NEXUS\NEXUS\scripts\build-provenance.test.mjs` | **31 passed, 0 failed** |
| Rust unit tests (`--features owner-laptop`) | `cargo test --manifest-path a:\NEXUS\NEXUS\src-tauri\Cargo.toml --features owner-laptop --lib -- commands router orchestrator stt hotkey wakeword_oww nlu_local tts_network ram_probe dyn_windows laptop_gate` | **550 passed, 0 failed, 2 ignored** (`3313` filtered out) |
| Rust unit tests (default build) | `cargo test --manifest-path a:\NEXUS\NEXUS\src-tauri\Cargo.toml --lib -- commands router orchestrator stt hotkey wakeword_oww nlu_local tts_network ram_probe dyn_windows laptop_gate` | **550 passed, 0 failed, 2 ignored** (`3313` filtered out) |

### Not Run Live
* App binary rebuild (`--owner-laptop`) and live runtime `[LAT]` benchmark comparison on `LAKSHYA-LAPTOP` are pending (deferred until requested).
