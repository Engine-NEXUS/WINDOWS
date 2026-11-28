# Synthesis: latency and production-readiness plan (intent pipeline + notification brain)

Source: two Opus 5.5 advisor reports (`01-…`, `02-…`) checked against the code. Timings are upper bounds from a Linux debug build or labelled estimates; **nothing was measured on Windows release**. Measure before and after every item.

## Corrections to the brief (the advisors read the code)
- BERT-Mini now runs **in-process via tract** (`nlu_local.rs`), ~18 ms/classify, ~+63 MB once loaded. No Python sidecar for NLU.
- 9Router order is Groq (gpt-oss-120b, 20b, qwen3-32b) -> Gemini flash-lite -> Cerebras; no streaming; up to 15 s per provider (worst case ~75 s); a new `reqwest::Client` per turn.
- `check_network()` is awaited on every regex miss (fresh HTTPS GET, 5 s timeout, after the 30 s throttle lapses).
- Online regex misses are treated as chat, never as commands.
- Ack phrases end with "." but TTS cache keys do not -> generic acks never hit the cache.
- Notification latency is dominated by **source poll loops**, not the 2 s ticker (Gmail ~46 s avg active, ~4 min when idle-polling; WhatsApp ~60 s; GitHub ~120 s).
- Speech budget (20 s gap, 6/hour) is shared by Medium and High; over-cap alerts become cards.

## Do first (small, high value)
| # | Change | Expected effect (basis) |
|---|---|---|
| 1 | Fix ack cache keys; pre-cache every orchestrator phrase | ~1-2 s off first audio on cloud turns (estimate; cache <5 ms is repo claim) |
| 2 | Use cached network flag, no awaited probe; failed cloud call triggers offline fallback | 100-400 ms on first miss, up to 5 s offline (estimate) |
| 3 | One shared HTTP client, warm on wake; hedged cascade capped ~6 s | 50-300 ms/turn; worst case 75 s -> ~6 s |
| 4 | 9Router voice tuning: `reasoning_effort: low`, cap ~160 tokens, stream sentences into chunked TTS | several hundred ms (estimate, must measure) |
| 5 | Notification polling: Gmail 20 s, WhatsApp 15 s, GitHub 60 s + ETag; same "user present" test as the policy | Gmail avg 46 s -> ~10 s; present-but-still 4 min -> ~10 s |
| 6 | Pre-render alert audio while it waits; ticker wakes on breakpoints | typical alert ~48 s -> ~11 s (estimate) |

## Then (measurement and quality)
- Per-turn latency trace + replay harness reporting wrong-action rate vs coverage (intent); hash-only decision log + recorded-fixture replay `nexus notify replay` (notifications). Prerequisite for tuning anything.
- Online-miss parallel classify with repeat-back confirmation, so reworded commands run (adds no wall time).
- Policy: per-tier budgets, cap the rolling Medium window (~30 min), one grouped digest after meeting/focus holds, no non-Critical speech during presentation/full-screen/Focus, dedupe Sentinel vs mailwatch, bound the handled-id set.
- Calibrate + int8-quantise the local model before using it online; embedding-router bake-off; streaming partials for prefetch only; regex property tests.

## Do not do
Local LLM / FunctionGemma as default, Picovoice Rhino (licence), executing on partial transcripts, RouteLLM, NEXUS-hosted push relays, learned/bandit timing for one user, AI-decided urgency by default, fuzzy subject merging.

## Unverified
Windows release timings, Groq latency at low reasoning effort, gpt-oss strict-JSON behaviour, Windows 11 DND via notification-state call, real TTS latency, Gmail delivery delay.

Full detail, citations, latency budgets, checklists and rollout exit criteria are in reports 01 and 02.
