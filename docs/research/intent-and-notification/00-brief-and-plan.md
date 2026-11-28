# Intent Understanding & Orchestrator + Notification Brain & Proactive Policy - research brief and plan

Written 2026-11-28 for an outside advisor (Claude Opus 5.5). Goal: **lower latency and make both features production-ready**, using open-source projects, research papers and real engineering sources. This brief states how the two features work in NEXUS TODAY (verified from code), what is suspected to be slow or fragile, the hard constraints, what to research and exactly what to hand back.

## 0. Hard constraints (do not propose anything that breaks these)

- **Free and BYOK**: users bring their own free Groq / Gemini / Cerebras keys. No paid service, no NEXUS-hosted inference.
- **Local RAM ceiling 600-700 MB** for the whole app (idle ~230 MB, active ~580 MB). A new local model must fit in the remaining budget or be lazy-loaded and unloaded.
- **Windows desktop app** (Rust + Tauri v2 + WebView2). English only. CPU-only inference (many users have no GPU).
- **Privacy**: raw audio and files stay on the device; only redacted text goes to the user's own cloud key.
- **Deterministic first**: the regex tier must stay the fast path; anything ML/LLM is a fallback or an accelerator, never a hard dependency. No feature may need the admin-only Qwen brain.
- Voice UX: an acknowledgement must be heard fast; a wrong action is worse than a slow one (confirmation gates exist for send/merge/order).

## 1. Intent Understanding & Orchestrator - how it works today

Code: `src-tauri/src/intent_parser.rs` (~8k lines), `center.rs`, `orchestrator.rs` (~6k), `command_center.rs`, `router.rs` (9Router), `nlu_client.rs`, `brain_client.rs`, `server/nlu/` (BERT-Mini ONNX, 55 intents / 51 slot labels, lazy Python sidecar on port 39218, 60 s idle kill), `stt*.rs`.

Pipeline for one spoken turn (`orchestrator::process_transcript`):
1. **STT** (Groq Whisper large-v3-turbo ~250 ms, or local Moonshine fallback) then a hallucination filter.
2. **Tier 1 - deterministic parse** (`parse_deterministic`): wake-word strip, phonetic mishearing normaliser, then ~60 hand-written regex parsers in a fixed priority order (dictation first, then domain parsers). Sub-millisecond. Returns `ParsedIntent` + `source` tag.
3. **Miss handling**: if online, send straight to cloud (no local ML, to save RAM); if offline, `parse_with_ml` (BERT-Mini NLU sidecar, cold start 1.5-3 s, optional Qwen brain on admin machines).
4. **Main Center** (`center.rs`): `action_disposition` (command evidence strength x speaker ownership x ghost session -> Allow / Clarify / AmbientDrop), `validate` (required slots / unheard garbage), `center_for` (which sub-center), `route_intent` (LocalCommand / Mcp / GitHub / Architect / WorkerBackend).
5. **Command Center** (`command_center.rs`): compound "X then Y" split + sequential execution, confirmation pauses, merged spoken result.
6. **Unmatched** -> 9Router (Cerebras -> Groq -> Gemini, ~240 ms claimed) -> Cloudflare Worker fallback (600-2100 ms).
7. Then ack -> action -> TTS (edge-tts cloud ~1.5-2 s uncached, cached phrases <5 ms, Piper local fallback).

Known/suspected latency and fragility points (verify, do not assume):
- Every utterance the regex tier misses pays: network probe (`check_network`, throttled) + a cloud LLM round trip, even for short commands that BERT-Mini could classify locally in <20 ms once warm.
- The BERT-Mini sidecar is a **Python process** (cold start seconds, JSON over HTTP on localhost, 60 s idle kill) - candidates: in-process ONNX (the app already embeds `tract`/`ort` for wake-word), tiny quantised model, or a trained embedding classifier.
- STT is **batch** (end-of-speech -> upload -> transcript). A streaming local partial transcript already exists for the live caption (`/stream` Moonshine WebSocket) but is not used for early intent.
- ~60 sequential regexes recompiled? (a regex cache exists in `regex_captures`, but the first match per pattern compiles at runtime) and ordering bugs (a prefix match swallowed the first half of compound commands until recently).
- Ack/TTS: first spoken feedback waits for cloud TTS unless the phrase is in the cached set.
- No intent-level **confidence calibration / out-of-scope rejection** story beyond temperature scaling in the BERT model; the regex tier has no confidence at all.
- No offline **evaluation harness** for end-to-end intent accuracy+latency on real utterances (a 50-row English fixture and a 52-phrase matrix exist; the BERT test set is 481 rows).
- Dataset: ~3,100 rows, 55 intents, collected by one speaker; speaker-independent text model.

## 2. Notification Brain & Proactive Policy - how it works today

Code (on `origin/main`, **not** on the current branch; read with `git show origin/main:<path>`): `src-tauri/src/proactive_policy.rs` (engine + 2 s ticker), `notify.rs` (event keys), `memcore/mailwatch.rs`, `memcore/mailtriage.rs`, `memcore/mailwording.rs`, `memcore/wa.rs` (WhatsApp), `watch_runner.rs`, `agent_watch.rs`, `google/sentinel.rs`, `diary.rs`, `habits.rs`. Docs: `docs/features/151-notification-brain-event-key-cooldown-and-short-notifications-plan.md`, `docs/testing/notification-brain-testing-and-research.md`, `docs/changes/157-160-*`.

What it does: sources (Gmail important-mail watcher, GitHub Actions/deploy watchers, WhatsApp priority people, agent watch, leave-by/timetable reminders, commute, deadlines) call `proactive_policy::submit_event(app, id, text, urgency, event_key)`. The engine decides: speak now / queue / show a sidebar card / drop.
- Urgency tiers Low / Medium / High / Critical. Medium: >=20 s spoken gap, <=6/hour, **per-event-key 5-minute rolling cooldown** with count-up ("Sir, N more since you last heard"). High: fixed 2-minute key guard, escalation and Critical break through. Held alerts become cards; a key is released if its alert expired unheard.
- Event keys (`notify.rs::event_key`): GitHub mail -> `mail:gh:<owner/repo>:<stem>`; thread id; sender+stem. Deterministic, no AI.
- Gating by context: meeting / focus mode / hand mode / ghost session / quiet mode hold Medium alerts rather than dropping them.
- Wording: local one-liner templates per category; optional cloud rewrite (default OFF).
Known gaps (from the repo's own testing doc): rolling Medium window can silence a long storm; sentinel vs mailwatch overlap; no replay harness (phase F); phase C cooldown values are guesses (5 min / 2 min) not tuned; no live-proof line yet; no user feedback loop (snooze/dismiss/"stop telling me about this") feeding policy; no learned interruptibility (time of day, activity); no digest/batching; no per-source quotas; id-dedup bug class (permanent drop of repeated ids) shows the engine needs property tests.

## 3. What to research (open-source, papers, engineering sources)

Cite real, checkable sources (URL, title, year). Prefer primary sources (papers, project docs/READMEs/source). If you cannot verify a number, say so; **never invent a benchmark**.

Intent & orchestration - candidates to evaluate (not a closed list): Rasa / DIET classifier, Snips NLU, Picovoice Rhino (licence?), Home Assistant "Assist"/`hassil` + `home-assistant-intents` (sentence-template grammar, speech-to-intent without LLM), Rhasspy/Voice2JSON, Mycroft Adapt/Padatious, Aurelio `semantic-router`, RouteLLM / FrugalGPT / FrugalGPT-style cascades, small function-calling models (Qwen2.5/3 0.5-1.5B, Gemma FunctionGemma, xLAM, Hammer, ToolACE; BFCL leaderboard), JointBERT / "BERT for joint intent classification and slot filling" (Chen et al. 2019), "Streaming/early intent from partial ASR" (SLU literature), speculative execution / "LLMCompiler" / parallel function calling, prefix-cache / prompt-cache for classification prompts, cascade with calibrated confidence + abstention (selective classification), ONNX Runtime int8 dynamic quantisation, in-process inference in Rust (`ort`, `tract`, `candle`), embedding+kNN intent routing (MiniLM / bge-small / gte-small, FastEmbed), CLINC150/OOS style out-of-scope detection, Alexa/Google voice assistant latency budgets, NLU-over-ASR-n-best / lattice robustness.

Notification brain & proactive policy: Prometheus Alertmanager (grouping, inhibition, silences, repeat_interval), PagerDuty / Opsgenie event orchestration & alert grouping, Novu / Apprise / ntfy / Gotify (digest, throttle, preferences), Home Assistant notify groups & "persistent notification" patterns, iOS Focus / Android adaptive notifications and notification channels, research on interruptibility and notification timing (Mehrotra et al. PrefMiner / "Intelligent notification management", Pielot et al. "Attention and notifications", Fischer et al. "Effects of mobile notification timing", Attelia, Okoshi et al. on breakpoints, Sarker et al. "Assessing the availability of users to engage in just-in-time intervention"), contextual bandits / Thompson sampling for notification policy (e.g. Spotify/Netflix/Duolingo public writeups, "Contextual bandits for notification timing"), alert-fatigue literature (healthcare alarm fatigue, SOC alert fatigue), digest / batching policies and their measured effect, deduplication via fingerprinting (fuzzy hashing, SimHash/MinHash for near-duplicate subjects), token-bucket / leaky-bucket rate limiting, priority queues with aging, "do not disturb" semantics, evaluation methodology (replay harness, offline policy evaluation, counterfactual / inverse propensity scoring).

## 4. What to hand back (per topic)

A single Markdown report with:
1. **Verdict on the current design**: what is already sound (keep), what is a genuine gap, what is over-engineering. Ground each point in the code or docs you read.
2. **Ranked recommendations** (max ~12): for each - the idea, evidence (named source + what it actually shows), concrete design for NEXUS (module/function level), **expected latency or quality effect with the basis for the estimate (measured, cited, or clearly labelled as estimate)**, RAM / dependency / licence impact, risk, effort (S/M/L), and how to **measure** it in this repo.
3. **Latency budget**: a proposed per-stage budget for a spoken turn (intent) / for a notification (event -> speech) and which recommendations buy which milliseconds.
4. **Production-readiness checklist**: observability (what to log/metric, cheap on-device), failure modes and fallbacks, rate limits, privacy, config/kill-switches, test plan (property tests, replay harness, mutation checks), rollout stages and exit criteria.
5. **Do-not-do list**: tempting ideas that violate the constraints, with the reason.
6. **Open questions / what could not be verified**.

Keep it decision-ready, not a literature survey; prefer fewer, stronger recommendations over a long list.
