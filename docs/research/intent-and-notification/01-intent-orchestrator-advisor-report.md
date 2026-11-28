# Intent Understanding & Orchestrator - advisor report (latency + production readiness)

Written 2026-11-28 by the outside advisor (Claude Opus 5.5) in answer to `00-brief-and-plan.md`, sections 0, 1, 3 and 4. Scope: the **intent** feature only (the notification brain is a separate report).

How to read the numbers in this report:
- **Measured**: I ran it in this repo, on the Linux dev container (4 cores) using the existing **debug** test binary `target/debug/deps/nexus_lib-eaefe49cbd85cbdd`. Release builds on Windows will be faster. Treat these as upper bounds and relative figures, not as Windows release timings.
- **Cited**: the number comes from the named source.
- **Estimate**: my judgement, labelled as such. Every estimate comes with a way to measure it.

---

## 0. Corrections to the brief (verified against code on the current branch)

| Brief claim | What the code actually does | Evidence |
|---|---|---|
| BERT-Mini is a **Python sidecar** on port 39218 with a 1.5-3 s cold start and a 60 s idle kill (`lazy_nlu.rs`). | **Wrong since 2026-10-02.** NLU runs **in-process** through `tract-onnx` (`nlu_local.rs`). `lazy_nlu.rs` no longer exists. The model loads on first use, is cached in a `static RwLock`, and is **never unloaded** (no idle path). Python remains only for **local STT** (Moonshine, `stt_server.py`, port 39217). | `nlu_local.rs:1-21, 44-45`; `nlu_client.rs:1-14`; `ls src-tauri/src` |
| Cold start is seconds. | **Measured (debug):** first call including model load ~30 ms of inference plus load, then **~17.5-18.6 ms per inference** (`pipeline_bench::bench_nlu_server`). Loading the model adds about **+63 MB peak RSS** (85 MB test process vs 22 MB for a router-only test). | runs in this session |
| 9Router order is Cerebras -> Groq -> Gemini, ~240 ms. | Order is **Groq (`openai/gpt-oss-120b` -> `gpt-oss-20b` -> `qwen/qwen3-32b`) -> Gemini `flash-lite-latest` -> Cerebras** (Cerebras was demoted because its free tier became a card-gated trial). The ~242 ms figure predates the switch to gpt-oss and has no measurement in the repo. | `router.rs:52-100, 153` |
| A miss pays a "network probe (throttled)". | Yes, and it is worse than it sounds. `check_network()` is **awaited inline** on every deterministic miss. It is throttled to 30 s, but when the throttle has lapsed it runs a fresh `reqwest::Client` `GET https://www.bing.com` with a **5 s timeout** before the turn can continue. So the first miss after 30 s of quiet pays a full DNS+TCP+TLS+HTTP round trip, and an offline machine waits up to 5 s before reaching the local ML fallback. | `orchestrator.rs:711`; `tts_network.rs:44-81`; `tts_edge.rs:240-265` |
| Online misses go to the cloud "for intent". | Online misses get **no intent classification at all**. They become `Unknown` and go to 9Router, whose system prompt is *conversational* ("Answer in 1-3 sentences"). A paraphrased **command** that the regex tier misses ("could you fire up spotify") is therefore *answered*, never *executed*, whenever the machine is online. This is a quality gap, not only a latency one. | `orchestrator.rs:704-730, 2364-2408`; `router.rs:129-139` |
| "Ack waits for cloud TTS unless the phrase is cached." | **There is a cache-key bug.** `ACK_PHRASES` are `"On it sir."`, `"Right away sir."`, `"Working on it sir."`, `"Let me check that sir."`, `"One moment sir."` (with periods). `CACHED_PHRASES` holds `"On it sir"` and `"Ok sir"` (no periods), and the lookup is an exact `HashMap::get(&text)`. **None of the five generic acks can hit the cache.** Four of them aren't pre-generated at all. `speak_line("Ok sir.")` misses for the same reason. The comment at `tts.rs:293` ("Acks like 'Ok sir.' were pre-generated at boot") is false. Every WorkerBackend ack therefore pays an on-demand edge-tts synthesis. | `orchestrator.rs:162-168, 195-221`; `tts.rs:179-191, 293-300, 587-605`; `frontend/src/net/orchestrator.ts:358-376` (ack -> `speak()` -> `speak_text`) |
| "~60 sequential regexes". | `parse_deterministic_inner` has **about 34 ordered top-level stages**. Together they make **86 regex call sites**, all going through `regex_match`/`regex_captures`. Those helpers share **one global `Mutex<HashMap<String, Regex>>`**. Every lookup allocates a `String` key (`entry(pattern.to_string())`) and takes the lock, even on a cache hit. On a miss, every stage runs; if the transcript starts with a wake word, the whole pipeline then runs a second time (`parse_deterministic` retry). **Measured (debug):** misses cost 0.46-1.1 ms once warm and 8.5 ms on the first miss (pattern compilation). The 100-command stress test averages 5.3 ms per command in debug. Release is unmeasured; my estimate is well under 1 ms. **This is not a meaningful latency source next to the network.** | `intent_parser.rs:334-586, 4624-4655`; bench runs |
| BERT has temperature calibration. | The in-process path uses **raw softmax** with a hard-coded **0.85** accept threshold (`nlu_client.rs:30`). No `temperature_calibration.json` ships in `src-tauri/resources/server/nlu/model/`, and `nlu_local.rs` never reads one. Latest audit: intent accuracy **84.18 %**, slot exact match **65.9 %**, targeted command/OOS **77.3 %** (`docs/research/nlu-model-data-audit-latest.md`). The 0.9004 candidate in AGENTS.md was never promoted. **Measured:** `"analyse pr 254 in zync"` was classified as `AnalyseLatestPr`, which drops the PR number, and `"merge pr 23 in owner/repo"`, `"close whatsapp"` and `"search for cats"` were rejected below the threshold. | `nlu_client.rs:22-48`; `nlu_local.rs:178-179`; bench run |
| Not stated in the brief. | `dispatch_to_worker` **builds a new `reqwest::Client` on every turn**, so every cloud turn opens a fresh TCP+TLS connection. The crate has 42 `Client::builder()` sites and no shared client. 9Router does not stream, sets no `reasoning_effort` for the gpt-oss reasoning models, and uses `max_tokens: 500` with per-provider timeouts of 15 s. The worst case before the Worker fallback is about **5 x 15 s** (sequential cascade). | `orchestrator.rs:2367-2373`; `router.rs:260-290`; `grep` |
| Not stated in the brief. | `ort` 2.0.0-rc.12 (ONNX Runtime) is **already in the dependency tree** through `piper-rs`. Running NLU on ORT would add no new transitive dependency. | `Cargo.lock:4219, 4444-4452` |
| Fixtures. | Measured: the e2e fixture passes **49/50** (known miss: `"close pr 5"` -> `close_app`). The accent fixture passes 14/15. | `tests/e2e_voice_fixture.rs` run |

---

## 1. Verdict on the current design

**Sound, keep it:**
- **Deterministic-first with typed `ParsedIntent` and a `source` tag.** This is the same split Home Assistant Assist uses: hassil sentence templates first, an LLM agent only if nothing matches ("Prefer handling commands locally"; [hassil, Apache-2.0](https://github.com/OHF-Voice/hassil); [HA AI blog 2025](https://www.home-assistant.io/blog/2025/09/11/ai-in-home-assistant)). The HA community reports that fallback mis-wiring there causes large latency regressions ([forum thread, 2.5 s -> 52 s](https://community.home-assistant.io/t/why-prefer-handling-commands-locally-increases-the-time-from-2-5s-to-52s/947662)). That shows the boundary between local and LLM must be explicit and measured, which NEXUS already does via `source`.
- **`center.rs` evidence x ownership -> Allow / Clarify / AmbientDrop.** This is a correct selective-execution design: weaker evidence buys a confirmation, not an action. It is the right hook for every ML/LLM tier below.
- **ML side-effect caps** (`cap_ml_window_open`, `sanitize_ml_intent`). These come from measured failures and should be kept and generalised.
- **In-process NLU (tract)**. It already removed the sidecar cost. The direction is right.
- **Ack emitted before the cloud call** on the WorkerBackend path (`orchestrator.rs:1455-1470`). The ordering is correct; only the audio path is broken (see the ack bug in section 0).
- **Command Center's conservative fallback** (any unparsable step -> no plan). A wrong compound is worse than a single intent.

**Genuine gaps (ranked by user-visible impact):**
1. The ack audio never hits the cache (bug). This is the biggest "it feels slow" contributor on cloud turns.
2. A network probe blocks the hot path. The fresh-TLS cloud call on every turn adds to it.
3. Online paraphrased commands are answered, not executed. There is no "act or answer" decision for misses.
4. 9Router is configured for latency badly: reasoning models run at default effort, there is no streaming, timeouts are long and sequential, and nothing hedges.
5. No calibrated confidence or abstention anywhere: raw softmax with a 0.85 constant; the regex tier has a fixed 1.0.
6. No per-turn latency trace and no replay harness, so none of the above can be measured end to end today.

**Over-engineering, or not worth effort now:**
- Optimising the regex tier for speed. At under 1 ms (estimate, release build) it is noise next to 100+ ms network stages. Precompiling at boot is enough. Do correctness work there instead: ordering and property tests.
- The admin-only Qwen brain in the compound planner (`build_plan_with_brain`) adds code paths that no family user can ever exercise. Keep it compiled out. Do not invest further.

---

## 2. Ranked recommendations

### R1. Fix the ack cache and make the first audio always local - **S**
- **Idea:** normalise TTS cache keys (trim, lowercase, strip trailing `.!?,`) at both insert and lookup. Pre-generate **every** constant the orchestrator speaks: all of `ACK_PHRASES`, `"Ok sir."`, the clarification prompts and the `validate()` prompts. For repeat-back acks (`"On it sir - analysing PR 254 in servx."`), play the cached generic prefix instantly. Synthesise the dynamic tail in parallel, or just show it as caption text.
- **Evidence:** the code (section 0). `tts.rs` documents its own cache path as `<5ms`.
- **Design:** add `fn cache_key(s:&str)->String` in `tts.rs`, used by `pregenerate_cache`, `speak_text`, `speak_cached`. Derive `CACHED_PHRASES` from a single `pub const` list that `orchestrator.rs` also uses, so they cannot drift. Add a unit test asserting every `ACK_PHRASES` entry hits the cache key set. Add a boot-time Piper fallback for the same list (already present for misses).
- **Expected effect:** WorkerBackend ack goes from an on-demand edge-tts synthesis to a cache replay. The brief puts uncached edge-tts at ~1.5-2 s (unmeasured, *estimate*). `tts.rs` claims <5 ms for cache hits (repo's own claim, also unmeasured). Expected gain: **about 1-2 s off time-to-first-audio on every cloud turn** (estimate; verify with R4's trace).
- **RAM / dependencies:** about 20 more short PCM clips. Estimate a few hundred KB each at 24 kHz mono f32, a few MB total. No new dependencies.
- **Risk:** negligible.
- **Measure:** log `tts: cache hit/miss` per turn. Add an `ack_audio_start_ms` field to the R4 trace and assert in a test that every `ack_for` output for `Unknown` hits the cache.

### R2. Take the network probe out of the hot path - **S**
- **Idea:** `process_transcript` reads the **cached** `NETWORK_UP` flag (non-blocking). The existing watchdog keeps refreshing it (`start_network_monitor`, `probe_due`). The *cloud call's own failure* (connect error or timeout) flips the flag to down and re-runs the turn on the local ML tier.
- **Evidence:** code (section 0). Standard practice: failure-driven circuit breaking instead of a pre-flight probe.
- **Design:** replace `check_network().await` at `orchestrator.rs:711` with `tts_network::is_network_up()`. In `dispatch_to_worker`, on a connect or timeout error (not 4xx), call `mark_network_down()`, then `parse_with_ml` + local route, and speak "I'm offline, sir" only if ML also misses.
- **Expected effect:** removes one fresh-connection HTTPS GET (estimate **100-400 ms**, depending on RTT) from the first miss after 30 s of quiet. When offline, it removes up to **5 s** of probe timeout (code constant).
- **RAM / dependencies:** none.
- **Risk:** a stale "up" flag sends one turn to the cloud while the network is actually down. A short connect timeout (R3) bounds that.
- **Measure:** `parse_end -> dispatch_start` in the trace (R4). It should be ~0 ms on all misses.

### R3. One shared HTTP client, pre-warmed on wake; hedged, short-timeout cascade - **S/M**
- **Idea:**
  - (a) Use a single process-wide `reqwest::Client` (`LazyLock`) with `pool_idle_timeout(90s)`, `tcp_keepalive`, `connect_timeout(2s)`, for 9Router, the Worker and edge-tts probes.
  - (b) When the wake word fires (or the hotkey is pressed), send a fire-and-forget cheap request to the first provider (e.g. `GET https://api.groq.com/openai/v1/models` with the user's key). The TLS connection is then warm while the user is still speaking.
  - (c) Replace the sequential 15 s per-provider cascade with **hedging**: if Groq has not returned headers within T_hedge (start at ~1.2 s, tune from p95), fire Gemini in parallel and take the first valid answer.
- **Evidence:**
  - [reqwest docs](https://docs.rs/reqwest/latest/reqwest/struct.Client.html): `Client` holds a connection pool and is meant to be reused.
  - [LiveKit rust-sdks PR #1285](https://github.com/livekit/rust-sdks/pull/1285): its author measured **7.0-9.8 ms per request with a cached client vs 36.5-41.4 ms with a fresh client** on a real HTTPS (Cloudflare) endpoint (third-party measurement; the handshake share grows with RTT).
  - Hedged requests for tail latency: Dean & Barroso, "The Tail at Scale", CACM 2013 ([doi 10.1145/2408776.2408794](https://doi.org/10.1145/2408776.2408794)).
- **Design:** `net_client.rs::shared()`. `router::route_question` takes `&'static Client`. `wakeword_oww` fire path calls `net_client::prewarm(provider)`, debounced to once per 60 s. Hedging lives in `router::route_question` via `tokio::select!` with a delayed second future. Cap total time at 6 s, then fall back to the Worker or say "the cloud is slow, sir".
- **Expected effect:** removes one TCP+TLS setup (1-3 RTTs) per cloud turn. **Estimate: 50-300 ms**, larger for users far from provider PoPs. Hedging cuts the worst case from ~75 s (code constants) to the cap of ~6 s, and trims p99 (no number until measured).
- **RAM / dependencies:** none (reqwest is already used).
- **Free-quota impact:** hedging spends a second request only on slow turns. Prewarming spends one cheap request per wake, at most one per minute. Check `/models` against the provider's request quota; if it counts, skip prewarm for that provider.
- **Privacy:** hedged text goes only to the user's own BYOK keys. It is already PII-redacted (`pii_filter::sanitize`).
- **Risk:** low.
- **Measure:** trace fields `cloud_connect_ms`, `cloud_ttfb_ms`, `provider`, `hedged:bool`. A/B with a settings flag.

### R4. Per-turn latency trace and an offline replay harness (prerequisite for everything else) - **M**
- **Idea:** a `TurnTrace` struct carried through `process_transcript`:
  - timestamps: `speech_end`, `stt_done`, `parse_done`, `tier` (`det` / `det-retry` / `nlu` / `cloud-act` / `cloud-chat`), `disposition`, `ack_audio_start`, `action_done`, `first_answer_audio`;
  - plus `provider`, `cache_hit`, `hedged`.
  The struct goes to an append-only local JSONL (rotated like `missed_intent_logger`). Then add a **replay harness**: a pure `decide(transcript, ctx, clock, net) -> Decision` extracted from `process_transcript`, i.e. everything up to the side effect. Run it over all of these:
  - the e2e fixture, the accent fixture and the 52-phrase matrix;
  - the BERT locked test set (512 rows);
  - a CLINC150 OOS sample ([Larson et al., EMNLP 2019](https://aclanthology.org/D19-1131/): classifiers "perform well on in-scope… struggle to identify out-of-scope");
  - the user's real `missed_intents.jsonl`.
- **Metrics:** tier hit rate, **wrong-action rate** (the safety metric), abstain/clarify rate, cloud-fallback rate, and per-stage p50/p95.
- **Evidence:** the brief's own gap list. Selective classification (Geifman & El-Yaniv, "Selective Classification for Deep Neural Networks", NeurIPS 2017, [arXiv 1705.08500](https://arxiv.org/abs/1705.08500)) frames this as a **risk-coverage curve**. That is the right plot for "a wrong action is worse than a slow one".
- **Design:** `orchestrator::decide` (pure) + `tests/intent_replay.rs`, with a `--report` that writes `docs/testing/intent-replay-latest.md`. CI gate: wrong-action rate on the safety set never rises. The `pipeline_bench.rs` module already exists; fold its numbers into the report and run it in `--release`.
- **Expected effect:** no latency by itself. It makes R1-R7 measurable and stops regressions.
- **Risk:** the refactor touches `process_transcript`, so keep the side-effecting shell thin.
- **Measure:** the harness *is* the measurement.

### R5. Tune 9Router for voice: low reasoning effort, short answers, streaming into the existing sentence-chunked TTS - **S**
- **Idea:** for `openai/gpt-oss-*` send `reasoning_effort: "low"` and `include_reasoning: false`, and set `max_tokens` to about 160 (a 1-3 sentence spoken answer). Set `stream: true` and feed sentences into the existing B2 sentence-chunked streaming TTS as they arrive. Keep the system prompt byte-stable and **first**, with per-user context after it, so Groq's automatic prefix cache can hit.
- **Evidence:**
  - [Groq reasoning docs](https://console.groq.com/docs/reasoning): `reasoning_effort` low/medium/high applies to gpt-oss-20b/120b ("low… a small number of reasoning tokens"); `include_reasoning` defaults to true.
  - [Groq prompt caching](https://console.groq.com/docs/prompt-caching): automatic on gpt-oss, identical-prefix hits give lower latency and cached tokens don't count toward rate limits. Groq publishes no latency figure.
- **Design:** `router::call_openai_compatible` gets per-model extra params. Add a streaming variant returning `impl Stream<Item=String>` (sentence-split). `dispatch_to_worker` passes the stream to the TTS chunker. Non-streaming stays as the fallback.
- **Expected effect:** fewer hidden reasoning tokens before the first visible token, and audio starts after the first sentence instead of the whole answer. **No published number. Estimate: several hundred ms off time-to-first-answer-audio** on typical 2-3 sentence answers. Measure it; don't trust this estimate.
- **RAM / dependencies:** none.
- **Risk:** low effort can reduce answer quality on harder questions. Keep `medium` for long or complex questions (heuristic: length > N words), or let the user pick.
- **Measure:** `cloud_ttfb_ms`, `first_answer_audio_ms` before and after, plus the existing `9router: … in {}ms` log.

### R6. "Act or answer" for online misses: a parallel structured classify call - **M**
- **Idea:** on a deterministic miss while online, fire **two requests concurrently**:
  - (1) the normal streaming chat answer (R5);
  - (2) a tiny classification call (`gpt-oss-20b`, `reasoning_effort: low`, `max_tokens` ~60). Its JSON schema has `kind ∈ {command, chat}`, `intent ∈ <closed enum of local intent labels>` and `slots`.
  If (2) returns a valid `command` whose slots pass `sanitize_ml_intent` + `center::validate`, cancel (1) and route the intent with `source = "cloud-llm"`. That source maps to **Medium/Weak evidence**, so side effects get a repeat-back Clarify (center.rs already does this). Otherwise speak (1).
- **Evidence:**
  - [Groq structured outputs](https://console.groq.com/docs/structured-outputs) lists strict `json_schema` mode for gpt-oss-20b/120b and states streaming and tool use are not supported together with it, which is why the two calls are separate.
  - Community reports say strict mode was ignored or erroring on gpt-oss at times ([Groq community #687](https://community.groq.com/t/structured-outputs-ignored-by-openai-gpt-oss-120b/687), [HF forum](https://discuss.huggingface.co/t/groq-route-intermittently-returns-json-validate-failed-with-strict-structured-outputs/179097)). So **always validate locally** and treat a parse failure as `chat`.
  - Speculative / parallel calls: LLMCompiler (Kim et al., ICML 2024, [arXiv 2312.04511](https://arxiv.org/abs/2312.04511)).
- **Design:** `router::classify_command(transcript, &INTENT_SCHEMA)`. The schema is generated from `labels.json` and the `intent_to_label` set, so it stays in sync. Map results through the existing `nlu_client::nlu_to_parsed_intent`, which already converts label + slots JSON to `ParsedIntent`.
- **Expected effect:**
  - *Quality:* paraphrased commands become executable online, which is the main gap in section 1.
  - *Latency:* no extra wall time, because the two calls run in parallel and the command path cancels chat.
  - *Coverage gain:* unknown until replayed over `missed_intents.jsonl` (R4).
- **Quota:** two requests per miss instead of one. The free Groq tier is per model per day (the router comment says ~1K req/day/model, *unverified*), and the classify call uses a different model ID from the chat call.
- **Risk:** the LLM invents slots, e.g. a contact name. Mitigated by validate plus repeat-back on every side effect. Never auto-execute send/merge/order. Those already have confirmation gates.
- **Measure:** replay-harness wrong-action rate for `cloud-llm`. Live: the share of misses that become actions, and the user decline rate at repeat-back.

### R7. Make the local ML tier trustworthy before widening it: calibrate, abstain, quantise; then use it online too - **M**
- **Idea:**
  - (a) Fit temperature scaling on the existing calibration split. Choose the accept threshold from a **risk-coverage curve** so that ML-sourced wrong actions stay ≤ a target (e.g. ≤1 % on the safety set) instead of a fixed 0.85. Pick per-intent thresholds where the data supports them.
  - (b) Quantise BERT-Mini with ONNX Runtime dynamic int8. Consider running it on **`ort`** (already in the tree through piper-rs) instead of tract.
  - (c) Once (a) passes, consult NLU on *online* misses too, before R6's cloud call. A calibrated high-confidence local hit needs no network.
  - (d) Add an idle unload after ~10 min to give the ~63 MB back.
- **Evidence:**
  - Temperature scaling: Guo et al., "On Calibration of Modern Neural Networks", ICML 2017 ([PMLR](https://proceedings.mlr.press/v70/guo17a.html)). One scalar, accuracy unchanged, "often the most effective" calibration method.
  - Selective classification: Geifman & El-Yaniv 2017 (above).
  - Int8 on CPU: a [Microsoft/Hugging Face write-up](https://medium.com/microsoftazure/faster-and-smaller-quantized-nlp-with-hugging-face-and-onnx-runtime-ec5525473bb7) reports up to ~6x over ORT FP32 on VNNI Xeons, smaller on AVX2, with accuracy on par.
  - [Intel Neural Compressor validated models](https://intel.github.io/neural-compressor/2.3/docs/source/validated_model_list.html) lists dynamic-quant accuracy deltas from 0 to about -3.4 % (worst on small datasets).
  - Whether tract runs `MatMulInteger`/`DynamicQuantizeLinear` well is **unverified**. I only found secondary sources ([DeepWiki summary](https://deepwiki.com/sonos/tract/3.1-onnx-support)), hence the suggestion to use ORT.
- **Design:** `server/nlu/calibrate_temperature.py` already exists; ship its output in `labels.json`. `nlu_local` reads `temperature` and `thresholds{}`, and `nlu_client` uses them instead of `0.85`. Quantisation: `onnxruntime.quantization.quantize_dynamic` in `export_onnx.py`, then gate promotion on the audit (accuracy, slot exact match, targeted OOS) **not dropping**.
- **Expected effect:**
  - *Latency:* measured ~18 ms (debug, tract, FP32) per local classification, versus a cloud round trip of hundreds of ms (estimate). Each calibrated local hit therefore saves roughly the whole cloud turn.
  - *Int8:* an estimated 1.5-3x faster and about 4x smaller weights on typical laptop CPUs (cited ranges, hardware dependent; must be measured on Windows).
  - *RAM:* measured +63 MB loaded today. Int8 should reduce it (estimate) and the idle unload returns it.
  - *Quality:* the real blocker is the **84 % / 77 % OOS** model. (c) must stay off until (a) shows an acceptable risk-coverage operating point. That may be a small coverage, and that is fine.
- **Risk:** without calibration, widening NLU use would raise wrong actions. Keep the Clarify mapping (`nlu` = Medium evidence).
- **Effort:** M. Measure with R4: the risk-coverage plot, plus `nlu_ms` in the trace.

### R8. Exemplar-embedding router as a bake-off candidate against BERT - **M (experiment)**
- **Idea:** keep a few exemplar utterances per intent, embed them once, and classify by nearest neighbour with a calibrated similarity threshold. That gives OOS rejection naturally: below threshold means "no route". New phrasings from `improve.rs`'s `suggested_phrases.json` become exemplars **without retraining**. Slots still come from the deterministic per-intent extractors and BERT's BIO head.
- **Evidence:**
  - [aurelio-labs/semantic-router](https://github.com/aurelio-labs/semantic-router) (MIT) implements exactly this: routes made of utterances, `fit()` threshold calibration on labelled data including "no route", and a local `FastEmbedEncoder` with `BAAI/bge-small-en-v1.5`. Its "milliseconds" claim comes without benchmark figures.
  - [Model2Vec](https://github.com/MinishLab/model2vec) (MIT) distils static embedding models of about 8-30 MB. It claims up to 50x smaller and "up to 30000x faster" on CPU than the source model with "a small drop in performance" (vendor claim). It also ships a `StaticModelForClassification` trainer.
  - Rasa's DIET (Bunk et al. 2020, [arXiv 2004.09936](https://arxiv.org/abs/2004.09936)) is the classic evidence that light joint intent+entity models are competitive with BERT for assistant NLU.
- **Design:** an offline bake-off only: run Python Model2Vec and bge-small kNN against BERT-Mini on the locked test set plus CLINC OOS plus targeted safety, via the R4 harness. Ship only if it wins on wrong-action rate at equal coverage. Ship via `ort` (bge-small) or a plain embedding lookup (Model2Vec: tokenise, mean the static vectors, which is trivial in Rust).
- **Expected effect:** unknown. Its value is cheaper extension (add exemplars, no retrain) and an OOS score, not speed (BERT is already ~18 ms debug).
- **RAM / dependencies:** Model2Vec about 8-30 MB on disk (cited). bge-small has ~33M parameters (model card), so expect more than BERT-Mini.
- **Risk:** low as an experiment.

### R9. Use streaming partials for **pre-fetch only**, never for execution - **M (defer until R1-R5 land)**
- **Idea:** when the live `stt:partial` (Moonshine `/stream`) already parses deterministically, warm whatever the final intent will need: the cloud connection (R3b), the NLU model load, the app-path lookup, the MCP connection. Execute only on the final batch transcript.
- **Evidence:**
  - The streaming SLU literature shows intent is often identifiable before the end of the utterance. The streaming end-to-end SLU framework ([arXiv 2105.10042](https://arxiv.org/abs/2105.10042)) reports the spotting position typically at about 2/3 of the utterance on its data.
  - Amazon's "Personalized Predictive ASR for Latency Reduction in Voice Assistants" (Interspeech 2023, [arXiv 2305.13794](https://arxiv.org/abs/2305.13794)) frames early action as a trade-off between gain and the cost of failed predictions, which is why this recommendation is prefetch-only. The abstract gives no figures.
- **Constraint:** the stream needs the local Moonshine sidecar running (RAM), so it is only "free" when that server is already up.
- **Expected effect:** small. It saves the warm-up steps listed. **Estimate: tens to low hundreds of ms on cold paths only.**
- **Measure:** the trace with and without prefetch.

### R10. Regex tier: correctness hardening, cheap speed hygiene - **S**
- **Idea:**
  - Prewarm the regex cache at boot: run `parse_deterministic` over the fixture rows on a background thread.
  - Look up with `get(pattern)` before `entry(pattern.to_string())` so hits don't allocate.
  - Move hot fixed patterns to per-call-site `LazyLock<Regex>`.
  - Add **property tests**: for every fixture command A and B, `"A then B"` must produce a 2-step plan and never A's intent with B's words in a slot. Wake-prefix retry must equal the plain parse. Unknown junk must never yield a side-effect intent.
  - Run the compound detection **before** `center::validate` (today it runs after, at `orchestrator.rs:1236-1244`). Otherwise a NeedSlot on the swallowed first half can preempt a valid compound.
- **Evidence:** measurements in section 0 (8.5 ms first-hit compile outlier in debug, ~0.5-1 ms warm misses in debug). The compound ordering bug class is recorded in the brief.
- **Expected effect:** removes the first-hit compile outlier and closes a correctness class. Speed otherwise unchanged (it is already negligible).
- **Measure:** `pipeline_bench` in `--release`; `proptest` in CI.

(R11-R12 are intentionally empty. These ten cover the evidence-backed wins. Anything else is in the do-not-do list.)

---

## 3. Latency budget

### 3a. Spoken command turn (end of speech -> user hears something)

| Stage | Today (basis) | Target | Bought by |
|---|---|---|---|
| Endpointing (silence detection) | ~400 ms limit (AGENTS.md, change 88) | unchanged (voice-accuracy program owns it) | - |
| STT (Groq turbo, upload+decode) | ~250 ms (brief claim, unmeasured here) | unchanged; local Moonshine ~165 ms (AGENTS claim) when offline | R3a shared client also applies to the STT upload (estimate: one handshake) |
| Deterministic parse | measured 0.5-1 ms debug warm, 8.5 ms first miss; release estimate well under 1 ms | ≤ 2 ms p99 | R10 |
| Miss -> network decision | 0 ms, or a probe (fresh HTTPS, estimate 100-400 ms; up to 5 s offline) | 0 ms | R2 |
| Local ML (when used) | measured ~18 ms debug (tract FP32) | ≤ 20 ms release | R7 |
| **Ack audio start** (cloud turns) | on-demand edge-tts (brief estimate 1.5-2 s) because of the cache bug | **≤ 50 ms after parse** | **R1** |
| Local action (open app, media) | action-dependent | ack and action within ~300 ms of `stt_done` (estimate target) | R1 (spoken "Ok sir." also cached) |
| Cloud answer, first audio | one fresh TLS connection + full non-streamed answer + edge-tts synth of the whole reply; no measurement exists | **≤ 1.2 s after parse, p50** (estimate target; validate with R4) | R3 (-1 handshake), R5 (low effort + streaming), R6 (no extra wall time) |
| Cloud worst case | ~5 x 15 s sequential (code constants) + Worker | ≤ 6 s, then a spoken "cloud is slow" | R3c |

Reference point for "feels instant": conversation-analysis work across 10 languages found typical turn-transition gaps of about 0-200 ms (Stivers et al., "Universals and cultural variation in turn-taking in conversation", PNAS 2009, [doi](https://www.pnas.org/doi/10.1073/pnas.0903616106)). That is why the **ack must be local and immediate** (R1) even when the answer cannot be.

### 3b. Notification (event -> speech)
Out of scope for this report (notification-brain advisor). The R1 cache fix and the R3 shared client help that path too wherever alert one-liners are templated.

---

## 4. Production-readiness checklist

**Observability (cheap, on device):**
- [ ] `TurnTrace` JSONL with the stage timestamps from R4, plus `tier`, `source`, `confidence` (calibrated), `disposition`, `provider`, `cache_hit`, `hedged`, `cancelled`. Rotate at 5 MB like `missed_intent_logger`. Log no transcript text unless the user opts in. Store the label and length only, because the transcript is already in `missed_intents.jsonl` for misses.
- [ ] Counters in `get_health_status`: cloud fallback rate, ack cache hit rate (target 100 % for constants), NLU accept/abstain counts, provider 429/401/timeout counts per day, p50/p95 per stage (rolling 200 turns).
- [ ] A startup check that asserts every orchestrator constant phrase is present in the TTS cache (R1). Log loudly if not.

**Failure modes and fallbacks:**
| Failure | Behaviour |
|---|---|
| Groq 429/401/404 (model retired) | next model -> Gemini -> Cerebras (exists); hedged (R3c); `probe_provider_health` already logs retired models |
| All providers fail or are slow | cap at 6 s, speak one cached line, log; the Worker remains the last resort |
| Network down mid-turn | connect error -> mark down -> local ML -> "I'm offline, sir" (R2) |
| NLU model missing or corrupt | `nlu_local` returns None (exists); the turn goes to cloud or Unknown |
| Structured classify returns invalid JSON or an unknown label | treat as `chat` (R6); count it |
| LLM-sourced side effect | always Clarify / repeat-back (center.rs evidence mapping); send/merge/order keep their hard gates |
| Barge-in during a hedged or streaming call | cancel flag checked between chunks; abort both futures |

**Rate limits and quota:**
- [ ] Per-provider daily counters (the vision module already has a Pacific-day quota pattern; reuse it) gate hedging and the R6 classify call. When a provider is near its limit, disable hedging first, then classify, never chat.

**Privacy:**
- [ ] Everything leaving the device goes through `pii_filter::sanitize` (already at `dispatch_to_worker` entry). Make sure the R6 classify call and the prewarm use the same choke point. Prewarm carries no user text.
- [ ] Turn traces stay local and hold no raw text by default.

**Config and kill switches** (settings.json, loose readers like the existing ones):
- `intentCloudClassify` (R6, default ON after the replay passes)
- `routerHedgeMs` (0 = off)
- `routerReasoningEffort` (`low` default)
- `nluOnlineTier` (R7c, default OFF until the calibration gate passes)
- `nluIdleUnloadMin`
- `netPrewarmOnWake`
- `turnTraceEnabled`

**Test plan:**
- [ ] Unit: cache-key normalisation; every ack constant hits the cache; `decide()` never awaits the network.
- [ ] Property (proptest): compound split invariants; wake-prefix idempotence; junk never yields a side-effect intent; `decide()` is deterministic for the same input and context.
- [ ] Replay (R4): fixtures + 512-row test set + CLINC OOS sample + `missed_intents.jsonl`, reporting wrong-action rate, coverage and per-tier latency. CI gate: wrong-action rate never rises; deterministic fixture ≥ 49/50.
- [ ] Mutation checks: flip the evidence mapping for `cloud-llm`/`nlu` to Strong and confirm the safety replay fails. Remove the R1 normalisation and confirm the cache test fails.
- [ ] Release-mode `pipeline_bench` on Windows, recorded in the replay report.
- [ ] Live (user-run, Windows): 30 cloud questions and 30 local commands with the trace on, comparing p50/p95 of `ack_audio_start` and `first_answer_audio` before and after.

**Rollout stages and exit criteria:**
1. **R1 + R2 + R3a + R4 trace** (no behaviour change except speed). Exit: ack cache hit rate is 100 % for constants; `parse->dispatch` is 0 ms on misses; no fixture regression.
2. **R5 + R3b/c** behind flags. Exit: `first_answer_audio` p50 improves with no rise in the provider error rate across a week of the user's own use.
3. **R6** behind a flag. Exit: in the replay, `cloud-llm` wrong-action rate ≤ the agreed target, with every side effect still confirmation-gated. Live decline rate at repeat-back < 10 % (suggested threshold, *estimate*).
4. **R7** (calibrate + int8) in the offline path first, then the online tier. Exit: the risk-coverage operating point is met on the safety set; RAM peak stays ≤ 700 MB with the model loaded (measure on Windows).
5. **R8/R9** only if the replay shows remaining misses those approaches would catch.

---

## 5. Do-not-do list

| Tempting idea | Why not |
|---|---|
| Local small LLM / function-calling model as the default miss handler (Qwen2.5/3 0.5-1.5B, [FunctionGemma 270M](https://ai.google.dev/gemma/docs/functiongemma/model_card), xLAM, Hammer) | Adds a llama.cpp-class runtime plus hundreds of MB, and CPU generation latency on the critical path. FunctionGemma's own card shows **BFCL Simple 61.6 zero-shot**, and Google positions it as a base for fine-tuning (58 % -> 85 % on its Mobile Actions eval *after* fine-tuning). That is not a drop-in improvement over a closed-set classifier, and the measured brain failures (`cap_ml_window_open` comments) show the risk. It also breaks "no feature may need the admin brain". At most, a future offline experiment. |
| Picovoice Rhino speech-to-intent | Proprietary engine. The free plan is described by Picovoice as for **non-commercial projects** (older coverage says 3 active users) ([Picovoice free-tier post](https://picovoice.ai/blog/introducing-picovoices-free-tier)). It conflicts with free/BYOK distribution. |
| Replacing Whisper with closed-vocabulary speech-to-phrase / constrained decoding (HA [speech-to-phrase](https://github.com/OHF-Voice/speech-to-phrase)) | Built for a fixed set of known phrases. Its README says it "is not a general purpose speech recognition system". NEXUS needs free-form slots (messages, search queries, dictation). |
| Executing on streaming partial transcripts | A wrong action is worse than a slow one. The early-action literature frames failed predictions as a real cost (2305.13794). Prefetch only (R9). |
| Sending every utterance to the cloud first, including ones the regex tier matches | Breaks the deterministic-first rule, adds a network dependency to commands that work offline today, and sends more text off-device. |
| RouteLLM / FrugalGPT strong-vs-weak LLM routing as "the router" | RouteLLM ([arXiv 2406.18665](https://arxiv.org/abs/2406.18665)) learns *which LLM* should answer from preference data, to cut cost. NEXUS's problem is *command vs chat* and *local vs cloud*, and it has no preference data. Not applicable now. |
| Micro-optimising the regex tier (RegexSet rewrites, Aho-Corasick) for speed | Sub-millisecond (release estimate) against hundreds of ms of network. Spend the effort on ordering and property tests (R10). |
| Widening the BERT tier to online misses before calibrating it | 84 % accuracy and 77 % targeted OOS (audit) at a raw-softmax 0.85 threshold would trade latency for wrong actions. Calibrate first (R7a). |
| Hard-coding a bigger timeout to "fix" slow providers | It makes the worst case worse. Hedge and cap instead (R3c). |

---

## 6. Open questions / not verified

1. **Windows release timings** for the regex tier, tract NLU and edge-tts synthesis of a short ack. All my figures are from a Linux debug build. The ack synthesis time (the brief's 1.5-2 s) is unmeasured, so R1's gain is an estimate until the R4 trace exists.
2. **Groq gpt-oss TTFT at `reasoning_effort: low`** versus the current default. Groq publishes no latency numbers for this or for prompt-cache hits.
3. **Groq strict structured outputs on gpt-oss** currently work per the docs, but community threads report it ignored or 400-ing at times. R6 must tolerate that, and it needs a live check with the exact model IDs.
4. **Gemini `flash-lite-latest` thinking behaviour and latency** were not verified in this session.
5. **Model files:** `nexus_nlu.onnx` and `nexus_nlu.onnx.data` are both ~17.6 MB. Check whether the weights are duplicated (an inline initializer *and* external data), which would waste disk and possibly load-time RAM.
6. **tract int8 operator support** was confirmed only by secondary sources, hence the `ort` suggestion in R7. `ort` 2.0.0-rc.12 is a release candidate; confirm it is acceptable as a direct dependency (it is already shipped transitively).
7. **Free-tier request quotas per provider** (the ~1K req/day/model in `router.rs` comments) need confirming against current provider docs before enabling hedging plus classify by default.
8. Whether `validate()` NeedSlot ever preempts a real compound in practice (R10). It needs a replay row to confirm.
