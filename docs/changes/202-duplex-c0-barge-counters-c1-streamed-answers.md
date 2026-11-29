# Change 202: interruption counters (C0) and answers spoken while the model writes them (C1)

Date: 2026-11-25. Plan: `docs/features/195-natural-conversation-and-interruption-plan.md`. Branch
`fix/memory-key-safety-dictation-ci` (working tree, not committed). **Not run live; nothing built into a release.**

## C0 — measure interruptions

- `src-tauri/src/barge_stats.rs` (new): one `[BARGE]` line per interruption attempt, printed when its outcome is
  known: `stop` / `route` / `resume` (a false cut: NEXUS carried on) / `dropped` (STT error, non-owner voice, empty).
  Shows onset→decision time, how many words of the reply had been played, and session totals. Attempts older than
  30 s are discarded.
- `wakeword_oww.rs`: `note_onset()` where the echo gate fires; `note_outcome()` on each `barge_classify` result and
  inside the `barge_resume` closure (dropped paths).
- `speech_sync.rs`: `heard_words()` + pure `count_heard()` from the caption tracks and playback cursor (also needed
  for C4).
- `latency.rs`: `[LAT]` lines of streamed answers end with `| streamed`; their `answer` stage is the first clause.
- `scripts/duplex_summary.py` (+ `_test.py`): reads a saved NEXUS log, reports attempts per outcome, false-cut rate,
  onset→decision median/p95, and reply latency split streamed vs not. `--json` writes the baseline report.

Not built in C0: the offline barge-gate replay over mixed WAVs (owner clips over NEXUS playback / TV). The summary
works from real logs only.

## C1 — stream the answer into speech

Behind the setting **`streamAnswers`** in `settings.json` (default **false**; kept by the settings `extra` map).

- `src-tauri/src/clause_stream.rs` (new, pure): SSE buffer, OpenAI-format and Gemini delta extractors (reasoning and
  thought parts ignored), `ClauseSplitter` (first clause may end at a comma after 28 chars; later clauses are whole
  sentences, cut at a comma only past 180 chars; decimals, abbreviations and initials never cut; markdown stripped).
- `router.rs`: `stream_question()` — same provider order and models as the batch cascade (`stream: true` for
  Groq/Cerebras, `streamGenerateContent?alt=sse` for Gemini). Falls to the next provider only if no clause was sent
  yet; once the user is hearing an answer a broken stream just ends it (`truncated`). 8 s to the first clause, 10 s
  idle limit. UTF-8 characters split across body chunks are carried over. Stops when the turn is cancelled or the
  speaker closes its channel.
- `tts.rs`: per-request clause channel (`open_answer_stream`, 60 s expiry). `speak_text` gained `stream`; with it,
  the text is the first clause and the rest is read from the channel into the existing streamed playback — one
  utterance, one engine, one volume lease, one caption timeline. A stop/barge-in closes the channel within 100 ms.
- `orchestrator.rs`: `cloud_dialog_context()` extracted (shared by the Worker path and streaming, no behaviour
  change). `try_stream_answer()` runs on the main chat path before `dispatch_to_worker`: emits `Result` with the first
  clause and `stream: true`, forwards clauses, then emits `answer:final` with every spoken clause and records the
  turn. Eligibility (`stream_eligible`): setting on, routable chat, not repo/PR analysis, not a how-to (those go to the
  sidebar whole), and name masking off (clauses would otherwise be spoken with "Person A" placeholders). Anything not
  streamed takes the unchanged path.
- Frontend: `ttsPlayer.ts` passes `stream` to `speak_text`; `net/orchestrator.ts` does not add the first clause to
  the transcript, adds the whole answer on `answer:final`, and uses it for the "did the reply end in a question" check.

Not streamed: the Worker fallback, compound commands, analysis replies, offline (local) answers.

## Verify

- Rust: 19 new unit tests + 3 mock-server tests (clause-by-clause delivery across split chunks incl. a split
  two-byte character, stop when the speaker closes, stop on cancel, 429 = failure). Two mutations (UTF-8 carry,
  stop-on-closed) each killed. Full lib: 3399 passed, 1 failed — `wakeword_oww::tests::seeded_wake_capture_opens_through_the_lifecycle`,
  which searches its own source for `"\n}\n"` and fails because this checkout has `wakeword_oww.rs` with CRLF line
  endings (not caused by this change).
- `cargo check --features custom-protocol,admin-brain` clean, no warnings in touched files.
- Frontend: `tsc` clean, vitest 1255 (2 new).
- Gates: IPC contract, turn-end, repo hygiene, dead-code ratchet (139 known, none new) pass.
- `scripts/duplex_summary_test.py`: 4 tests pass (run without pytest; pytest is not installed here).

## Live results (2026-11-25, real Groq + real Edge voice, outside the app)

Run with `src-tauri/src/stream_bench.rs` (ignored tests, owner's own keys from Credential Manager; only Groq is
configured on this laptop). Estimated first sound = model time + Edge synthesis of the first spoken piece; both paths
share speech-to-text, the frontend hop and audio start, which are not included.

| | Run 1 (before list fix) | Run 2 (after list fix, slower network) |
|---|---|---|
| Batch: whole answer, median / p95 | 615 / 749 ms | 648 / 1596 ms |
| Stream: first clause, median / p95 | 520 / 663 ms | 480 / 1155 ms |
| Batch: est. first sound, median / p95 | 1339 / 1723 ms | 1402 / 2923 ms |
| Stream: est. first sound, median / p95 | 1074 / 1764 ms | 1319 / 2858 ms |
| Failures | 0 / 20 | 0 / 20 |

- **Gain is real but modest: about 85–265 ms at the median (6–20 %).** Groq writes a whole 1–3 sentence answer in
  ~0.6 s, so there is little left to win on the model side. Streaming pays off most when the model is slow: in run 2 it
  saved 2.4 s, 1.9 s and 1.2 s on the three slowest batch answers.
- **The Edge voice is now the bottleneck.** Synthesis of one piece took 285–2632 ms; the same 83-character text
  took 1088 ms and then 1394 ms. By length (5 repeats each, `edge-synth-by-length-20261125.json`): 14 chars median
  443 ms, 37 chars 336 ms, 68 chars 746 ms, 111 chars 539 ms — weakly length-dependent, floor ~300 ms. C1 does not fix
  this; playing Edge audio as it arrives (instead of after the whole piece is synthesized) is the next lever.
- **Stopping works on the real provider:** playback gone after the first clause → model stream ended 23 ms later
  (1 extra clause in flight); turn cancelled → ended 2 ms later, 0 extra clauses. Bad keys → nothing streamed, normal
  path used, 355 ms.
- **Clause quality fix found live:** run 1 cut inside lists ("the process plants, ‖ algae, and some bacteria",
  "like temperature, ‖ rain or wind"). The first clause now ends early at a comma only when the next word starts a
  new clause (which / while / though / then / because / an "-ing" verb, …); colon and semicolon still cut. Single
  `*` emphasis is now stripped. Run 2 had no list cuts. Regression test `real_answers_are_not_cut_inside_lists`
  uses the live examples; removing the rule makes it fail.
- Full lib after these fixes: 3402 passed, 2 failed — the CRLF one above, and
  `test_seeded_capture_keeps_post_detection_speech`, which passed in the first full run and passes alone every time
  (it changes the shared capture buffer without a lock, so it races with other capture tests; not touched by this
  change). New tests: clause feed (order, stop within 150 ms closes the writer's channel).
- Verdict against the plan's C1 gate (median first sound ≤ 900 ms): **not met yet** — about 1.1–1.3 s before
  speech-to-text is added. Keep `streamAnswers` off by default until the Edge-side change lands and a live app run is
  measured.

## Not verified (owner steps)

- Anything live: first-sound latency, Gemini's stream format, a barge-in in the middle of a streamed answer, meeting
  mode with a streamed answer, captions across clause gaps.
- To try: set `"streamAnswers": true` in `%APPDATA%\com.nexus.assistant\settings.json`, rebuild, ask ten chat
  questions, save the console log, then `python scripts/duplex_summary.py <log>`. The C1 gate is a median first sound
  ≤ 900 ms on 50 questions.
- `origin/main` was not merged before this work: 7 files it changes also carry uncommitted admin-ceremony edits here.
