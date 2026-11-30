# Change 203: the Edge voice plays as its audio arrives

Date: 2026-11-25. Plan: `docs/features/195-natural-conversation-and-interruption-plan.md` (follow-up to change 202,
whose live run showed the Edge voice was the bottleneck). Working tree, not committed. **Not heard in the live app.**

## Why

Measured live (`edge-first-audio-20261125.json`): Edge sends the first audio bytes ~200 ms after the request
(176–254 ms), but the whole piece takes 262–844 ms. The app collected all of it (`EdgeTtsClient::synthesize`) and
decoded it before playing a sample. Edge sends ~3 s of speech in ~350 ms, so playback started early does not run dry.

## What

**On by default** (owner decision 2026-11-25). `"edgeAudioStream": false` in `settings.json` is a hidden emergency off switch, not a Settings option.

- `src-tauri/src/tts_edge_stream.rs` (new): `stream_sentence()` opens the crate's `stream()` on the shared warm
  client, feeds the MP3 bytes to a decoder thread (`symphonia` through a blocking channel reader) and returns the
  first piece once 120 ms of audio exists (4 s limit, else the caller uses whole-piece synthesis); later pieces are
  400 ms. `PieceAssembler` (pure) files each Edge word-boundary into the piece where the word starts, relative to that
  piece, which is what the player already expects. Dropping the receiver (stop / barge-in) stops the decoder and the
  network stream. Success / failure feed the existing Edge health breaker.
- `tts_edge.rs`: `open_stream`, `note_stream_ok` / `note_stream_failed`, shared `speak_options`.
- `tts.rs` `speak_streaming`: when the setting is on, the network is up, Edge is healthy and the sentence is not
  cached, the first sentence streams; its remaining pieces are forwarded ahead of later sentences. If the stream breaks
  after audio played, the sentence is synthesized whole and only the unheard tail is played (`tail_after`). A single
  cloud sentence now also takes this path (it used to wait for whole synthesis). Cached lines and the local / Windows
  voices are unchanged.
- `Cargo.toml`: `symphonia` (mp3 only) as a direct dependency — already locked via rodio; `Cargo.lock` gains one
  reference line, no new crate.

## Verify

- Unit: 5 `tts_edge_stream` tests (piece sizes, word filing incl. late words, channel reader), `tail_after`.
- Live decode equivalence: a real Edge MP3 fed in 700-byte chunks decodes to exactly the same 87,552 samples as the
  whole-file decode (10 pieces).
- Live, 4 sentences × 5 alternating pairs (`edge-audio-stream-live-20261125.json`): **first piece median 189 ms /
  p95 341 ms vs whole piece 362 / 650 ms.** Every pair: identical sample count and identical caption word count.
- Live, 20 questions through Groq (`stream-answers-live-20261125-run3.json`), estimated first sound (model + voice;
  speech-to-text and the frontend hop not included):

  | | median | p95 |
  |---|---|---|
  | Today: whole answer, whole voice piece | 1174 ms | 1778 ms |
  | Streamed answer only (`streamAnswers`) | 1231 ms | 1719 ms |
  | Streamed voice only (`edgeAudioStream`) | 752 ms | 1095 ms |
  | **Both** | **712 ms** | **932 ms** |

  Both together: −39 % median, −48 % p95. The voice streaming does most of it. In this run the answer streaming alone
  did not beat batch (network noise; runs 1–2 of change 202 gave −6 % to −20 %). Caveat: in this benchmark the
  streamed-voice timing always ran right after the whole-piece timing for the same text; the dedicated alternating test
  above confirms the gap.
- Full lib 3408 passed; the same 2 pre-existing wakeword failures as change 202. Dead-code ratchet (none new), IPC
  contract, hygiene pass.

## Not verified

- Heard in the app: seams between pieces, caption timing across pieces, the orb's beat (its envelope is now
  normalised per piece), barge-in during a streamed sentence, slow / dropping networks.
- Turn both settings on to try: `"edgeAudioStream": true, "streamAnswers": true` in
  `%APPDATA%\com.nexus.assistant\settings.json`, rebuild, then compare `[LAT]` lines with
  `python scripts/duplex_summary.py <log>`.
