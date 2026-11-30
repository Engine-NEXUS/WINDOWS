# 209 - Latency quick wins (intent pipeline and notifications)

From the advisor research in `docs/research/intent-and-notification/` (branch `claude/nexus-dexter-comparison-1j45rz`). Each finding was re-checked against current `main` first; several had already been fixed or differed, and those were not "fixed" again.

## Checked against main, and what that changed
| Advisor finding | On main | Done |
|---|---|---|
| Ack phrases never hit the TTS cache (period vs no period) | Already fixed: `insert_cached` stores both forms | Added the 8 fixed `ack_for` lines that were still not pre-rendered, with a test that pins every fixed ack |
| `check_network()` awaited on every regex miss | True | Stale answers now return at once and refresh in the background; only the very first turn waits |
| New HTTP client per cloud turn | True (`orchestrator.rs`) | One shared client (`router::shared_client`), warmed when the wake word fires (rate-limited) |
| Cascade could take ~75 s | No: the whole cascade is already capped at 15 s | Spoken turns give each provider 6 s so a hung one cannot use the cap |
| 9Router has no `reasoning_effort`, 500 tokens | True | `reasoning_effort: "low"` on Groq gpt-oss for spoken turns only, 300 tokens |
| Gmail 90 s poll on a 30 s tick; present-but-still user polled every 8 min | True | Tick 5 s, poll 20 s, presence = the speech policy's own test (`someone_is_here`) |
| WhatsApp 45 s on a 30 s tick | True | Tick 5 s, poll 15 s, same presence test |
| GitHub polls about every 2 min | No: 15 min (tests pin it) | Not changed (see below) |
| 2 s policy ticker | True | 500 ms while something is held, 2 s when idle |
| Alert audio synthesised only at speak time | True (`prepare_private_line` exists for the briefing) | Held alerts are rendered ahead, memory only, at most 3 kept (`alert_prerender.rs`) |

## Measured
`scripts/latency_reasoning_effort_check.py` against Groq (6 short spoken-style questions, small sample):

| Model | Setting | Median | Completion tokens/question |
|---|---|---|---|
| gpt-oss-120b | default, 500 | 475 ms | 94.7 |
| gpt-oss-120b | low, 300 | 400 ms | 33.0 |
| gpt-oss-20b | default, 500 | 442 ms | 76.5 |
| gpt-oss-20b | low, 300 | 331 ms | 40.2 |

None empty or cut off. `qwen/qwen3-32b` returned 404 (model no longer offered); the cascade already falls through it.

## Not done, on purpose
- **GitHub polling and ETag**: needs conditional requests and rate-limit accounting that cannot be tested without a live token. Left at 15 min.
- **Streaming sentences into chunked TTS**: a larger change; not a quick win.
- **Offline fallback when a cloud call fails** (rather than relying on the probe): not done; the probe is now only a hint refreshed in the background.

## Verify
Pure logic was compiled and tested in isolated crates (the full Tauri crate cannot build on Linux): network plan and stale-answer timing (12 tests incl. 2 new), router request body / timeouts / warm-up spacing (4 new), alert pre-render bookkeeping (3 new), mailwatch pass scheduling (2 new). The rest (orchestrator, proactive policy engine tests, wake hook, TTS) is checked by CI (`rust-check-windows`). Not measured live: end-to-end alert latency and warm-up gain on a real Windows install.

## Merged with `test/pending-work-2026-11-30` (changes 202-205)
That branch adds streamed answers (`streamAnswers`, off by default), Edge audio that plays as it arrives (on by default), a chosen-voice setting with Edge fallback, the Settings-save key-deletion fix, WeSpeaker Voice Lock, interruption counters and the administrator ceremony (face side not built). Its own live runs measured first sound 1174 ms -> 712 ms median with both streaming settings on.
Integration made here: the streamed spoken lane uses the same body as the batch lane (low reasoning effort on Groq gpt-oss, 300 tokens; `router::stream_body`, tested), and the answer streamer uses `router::shared_client()` (warmed on wake) instead of a new client per turn. One textual conflict (`router.rs` test module); both sets of tests kept.
Still open from that branch's own notes: the stock acknowledgement ("Working on it sir", about 1.9 s) plays before the answer and the answer waits for it; suppressing it once answer text is arriving is not built.
