# Session Research Note: Process & State RAM Breakdown and End-to-End Latency Roadmap (2026-11-30)

This note captures the code-verified **state-by-state RAM audit** across NEXUS (`Idle`, `Speaking`, `Hand Mode`, `Ghost Mode`, `Ghostwriter`) and the **end-to-end latency architecture & optimization roadmap** (`Tier 1` and `Tier 2`).

> **Scope note**: Items marked **Implemented in Change 219** are already live in source ([219-ram-optimization-and-process-probe.md](../changes/219-ram-optimization-and-process-probe.md)). Remaining latency items (`Tier 1` / `Tier 2`) and structural RAM refactors (`R3`, `R6`, `R7`) are researched and proposed only.

---

## Part 1 — Resident Models & Child Processes Across All 5 States

### Terminology on Windows
* **Commit (Private Bytes)**: Memory committed by the OS for a process (now sampled for `nexus.exe` via `ram_probe::current_commit_bytes()` using Win32 `K32GetProcessMemoryInfo`).
* **Working Set (WS)**: Physical RAM currently mapped into the process (sampled across `nexus.exe` + descendant `msedgewebview2.exe`, `python`, and `node` processes by `ram_probe::sample_now()`). Because NEXUS applies **EcoQoS** (`power.rs`) and WebView2 **Low-Memory Mode** (`mic_permissions.rs`), Windows trims idle WS aggressively while Commit reflects reserved allocations.

### Process & Model Inventory

| Component / Process | Artifact Size on Disk | Engine / Process | Lifecycle & Optimization Status |
|---|---|---|---|
| **openWakeWord** (`wakeword_oww.rs`) | `melspectrogram.onnx` (1.04 MB) + `embedding_model.onnx` (1.27 MB) + `nexus.onnx` (0.82 MB) | `tract-onnx` (in `nexus.exe`) | Always resident from boot. |
| **Silero VAD v4** (`vad.rs`) | `silero_vad_v4.onnx` (1.72 MB) | `ort` (`onnxruntime.dll` in `nexus.exe`) | Enabled by default (`read_vad_silero` defaults `true` in `commands.rs`). Loaded on capture thread init. *(Candidate R3)* |
| **Smart Turn v3.2** (`turn_detect.rs`) | `smart-turn-v3.2-cpu.onnx` (8.28 MB) | `ort` (`onnxruntime.dll` in `nexus.exe`) | Enabled by default (`read_smart_turn` defaults `true` in `commands.rs`). *(Candidate R3)* |
| **NLU BERT-Mini** (`nlu_local.rs`) | `nexus_nlu.onnx` (16.78 MB) + `.data` (16.78 MB) = **33.56 MB** | `tract-onnx` (in `nexus.exe`) | **Implemented (219)**: Skipped when online (`wakeword_oww.rs`); unloads after **5 min** idle (`nlu_local.rs`, `tts_network.rs`). |
| **WeSpeaker Voice Lock** (`speaker_embed.rs`) | `wespeaker_en_voxceleb_resnet34.onnx` (25.31 MB) | `ort` (in `nexus.exe`) | Lazy `OnceLock` on first Voice Lock verification / enrollment. |
| **Kokoro-82M TTS** (`tts_kokoro.rs`) | Quantized ONNX (~88.1 MB) + `misaki-rs` dict | `ort` (in `nexus.exe`) | Unchanged: unloads **10 min** after cloud recovery or after 10 idle minutes offline (a shorter timing was reverted in review). |
| **`stage` WebView2 tree** | WebGL orb, captions, ghost ring, Ghostwriter card | 6 Chromium/WebView2 procs | Always on; runs `set_low_memory_mode`. |
| **Dynamic WebView2 panels** (`dyn_windows.rs`) | `sidebar`, `settings`, `agent-island`, `notify-toast`, `architect-map`, `maps-panel`, `place-card`, `setup` | Separate WebView2 trees per open window | Unchanged: applying the low-memory target to windows in use was reverted in review. `agent-island` auto-destroys when no agents run. |
| **`hand` WebView2 window** (`hand/mod.rs`) | MediaPipe `hand_landmarker.task` (~7.5 MB) + WASM (~9.1 MB) + 640x480@30fps webcam | `hand` WebView2 renderer & GPU procs | Destroyed on exit or 60 s no-hand timeout; **intentionally keeps normal memory target** for smooth 30 fps tracking. |
| **Python Moonshine STT** (`lazy_stt.rs`) | `stt_server.py` (default `small_streaming`) | Child `python.exe` (`127.0.0.1:39217`) | Started only when Groq is absent/failing or `localSttOnly: true`. Killed after **60 s** idle (kept alive during Ghost Mode). |
| **Node Agent Watch** (`agent_watch.rs`) | `server.cjs` | Child `node.exe` (`127.0.0.1:39222`) | Lazy on `"watch <agent>"`; killed after **10 min** idle. |

---

### Behavior Across the 5 User States

```mermaid
flowchart TD
    IDLE["1. Idle State<br/>nexus.exe + stage WebView2<br/>No online BERT-Mini preload (about -42 MB)"]
    IDLE -->|"Edge TTS (Online)"| SPK_ON["2a. Speaking (Online Edge)<br/>Small streaming audio buffers (+5-15 MB)<br/>Same OS process tree"]
    IDLE -->|"Kokoro TTS (Offline)"| SPK_OFF["2b. Speaking (Offline Kokoro)<br/>+340-400 MB while speaking<br/>Reclaimed after 10 min"]
    IDLE -->|"'Hand mode'"| HAND["3. Hand Mode<br/>+hand WebView2 + MediaPipe (+150-300 MB)<br/>Normal WebView2 mem target preserved"]
    IDLE -->|"'Ghost mode'"| GHOST["4. Ghost Mode<br/>In-process UIA + AEC3 + hot-mic (+10-30 MB online)<br/>(+Python STT if localSttOnly)"]
    IDLE -->|"Hold Copilot/Ctrl+Space or 'type for me'"| GW["5. Ghostwriter (Voice Typing)<br/>16kHz PCM ring + WAV upload (+2-10 MB online)<br/>(+Python STT only if localSttOnly)"]
```

1. **Idle State**: Runs `nexus.exe` + `stage` WebView2 (plus `agent-island` only while external coding agents are active). Skipping the online preload of the offline command model avoids about **42 MB** after the first wake (an earlier measurement; not re-measured).
2. **Speaking State**:
   * **Online (Edge TTS streaming)**: Stays in-process with small decoded PCM chunks (`FIRST_PIECE_MS = 120` in `tts_edge_stream.rs`), ~5–15 MB transient delta.
   * **Offline (Kokoro-82M)**: Allocates ~340–400 MB (`misaki-rs` + ONNX session), reclaimed after 10 minutes of restored internet or of offline silence.
3. **Hand Mode State**: Spawns the `hand` WebView2 window (`8x8` hidden active window or `300x250` camera preview) + MediaPipe GPU/CPU landmarker (~150–300 MB temporary delta while active), destroyed automatically on exit or 60 s without a hand. It keeps the normal memory target.
4. **Ghost Mode State**: Runs inside `nexus.exe` (`sonora` AEC3 barge gate, `directed` gate, UIA tree walk, 5-item follow-up queue) + Ghost ring inside `stage` (~10–30 MB online delta; transient ~10–25 MB during screenshot analysis; adds Python Moonshine STT only when offline/`localSttOnly`).
5. **Ghostwriter State**: Captures in-process 16 kHz `f32` PCM (max ~3.84 MB for 60 s held) + WAV upload copy (`~1.92 MB` max), rendering `NotTypedCard` inside `stage` (~2–10 MB online delta).

### Remaining Unimplemented Structural RAM Opportunities
* **R3 (Medium)**: Lazy-load `Silero VAD` / `Smart Turn` (`ort` runtime) on first capture instead of at boot, or port to `tract-onnx` to avoid loading `onnxruntime.dll` during pure idle.
* **R6 (Medium-High)**: Consolidate `agent-island` directly into the `stage` WebView2 overlay instead of a separate WebView2 renderer while coding agents are open (~80–150 MB saving).
* **R7 (High)**: Consolidate headless `hand` tracking (`handShowCamera = false`) into `stage` or offscreen WebRTC worker (~100–150 MB saving during Hand Mode).

---

## Part 2 — End-to-End Latency Findings & Optimization Roadmap *(Research / Plan Only)*

### Where Latency Accumulates Today

```mermaid
sequenceDiagram
    participant Mic as Rust Mic / Wake
    participant Web as WebView2 Stage
    participant Orch as Orchestrator & Cloud
    participant TTS as Rust TTS & Audio Out

    Note over Mic: 250ms unconditional BARGE_DAC_DRAIN_MS even when silent
    Note over Mic: 400-800ms endpointing + batch STT upload
    Mic->>Web: emit("stt:transcript")
    Note over Web: recorder.ts dynamic await import()
    Web->>Orch: invoke("orchestrator_process")
    Orch->>Web: ack ("Working on it sir")
    Orch->>Web: result
    Note over Web: wsBridge 120ms sleep + 3 sequential IPCs
    Web->>TTS: invoke("speak_text")
    Note over TTS: Fresh OutputStream::try_default() + speech_sync Condvar wait
```

### Prioritized Optimization Roadmap

#### Tier 1 — Low-Risk High-Gain Wins
| # | Opportunity | Target File(s) | Root Cause Addressed | Estimated Gain |
|---|---|---|---|---|
| **1A** | **Defer stock ack (`"Working on it sir."`) by 400–500 ms** on `can_route` turns | `orchestrator.rs`, `wsBridge.ts` | Stock ack starts playing before 9Router returns, causing premature `stopTts(false)` cutoff | Eliminates TTS restart hiccup (**~150–300 ms**) |
| **1B** | **Default `streamAnswers = true` & prune 404 `"qwen/qwen3-32b"`** | `commands.rs`, `router.rs` | Waits for full LLM text instead of streaming clauses into `tts_edge_stream` (`1174 -> 712 ms` median measured in [209](../changes/209-latency-quick-wins.md)) | **~400–500 ms** on spoken Q&A |
| **1C** | **Conditional `BARGE_DAC_DRAIN_MS` (`250 ms`)** | `wakeword_oww.rs`, `orchestrator.rs` | Sleeps 250 ms after every neural wake even when NEXUS was completely silent | **-250 ms** on idle neural wakes |
| **1D** | **Prewarm cloud clients on Hotkey & Copilot wake + reuse Worker client** | `hotkey.rs`, `stt.rs`, `orchestrator.rs` | `Ctrl+Space` & `CopilotButton` skip `router::warm_on_wake` / `tts_edge::prewarm` / `stt::shared_client`; Worker fallback creates fresh `reqwest::Client` | **-150 to -250 ms** on cold/hotkey wakes |
| **1E** | **Remove `wsBridge.ts` `120 ms` sleep & collapse 3 sequential `ttsPlayer.ts` IPCs** | `wsBridge.ts`, `ttsPlayer.ts`, `tts.rs` | Fixed `120 ms` wait + sequential `isMeetingActive` / `stopTts` / `getSavedSettings` IPCs + `500 ms` post-speech sleep in `tts.rs` | **-150 to -250 ms** per spoken reply |
| **1F** | **In-memory `SettingsCache`** | `commands.rs`, `memcore/mod.rs` | Repeated synchronous `settings.json` reads & parses per turn | Eliminates per-turn disk/JSON I/O |

#### Tier 2 — Deeper Architectural Gains
* **2A (`-30 to -120 ms`)**: Persistent `tts-audio-out` WASAPI `OutputStream` worker (mirroring `wake_cue.rs`) with idle close + error reopen for headset changes.
* **2B (`-100 to -250 ms`)**: Pre-import `recorder.ts` modules at boot and cap/remove blocking `speech_sync` `Condvar` wait when `stage` is already visible; longer-term, run Rust-direct transcript -> orchestrator -> TTS with asynchronous UI mirroring.
* **2C (`-150 to -250 ms`)**: Reuse assembled `stt_stream` final text on Deepgram / local Moonshine streaming sessions, and trim leading/trailing silence before batch Groq WAV upload.
* **2D**: Benchmark `wakeVerifyMode: "tiered"` (`wakeVerifyHigh: 0.92`) and `turnEagerness: "high"` (`240 ms`) via `wake_calibrate.py`, and swap `orchestrator.rs` `20 ms` cancel poll for `tokio::sync::Notify`.
* **2E (`1–3 s` per Ghost workflow)**: Replace blind `sleep` waits in `live/commands/{whatsapp,launcher,browser,keyboard}.rs` (`3,800 ms` across WhatsApp steps, `2,500 ms` launcher, `1,000 ms` browser) with `wait_until(max_timeout, poll=25ms, predicate)`.
* **2F (Boot speed)**: Profile `[BOOT-TIMING]` (`boot.rs`) and parallelize `app_registry::init()` / `wakeword_oww` load ahead of blocking `stage_show_sync`.
