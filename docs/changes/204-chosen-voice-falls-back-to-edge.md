# Change 204: choose the voice that speaks for NEXUS; Edge takes over when it fails

Date: 2026-11-25/26. Owner decision (2026-11-25): Edge streaming is not an option (on by default, change 203); the
setting is instead *which voice speaks*: the local voice or any API voice, and if it breaks NEXUS falls back to Edge.
Order chosen by the owner: **chosen voice → Edge → local Kokoro (offline) → Windows voice.** All providers offered.
Working tree, not committed. **Not heard in the live app.**

## What

- `src-tauri/src/tts_voice_provider.rs` (new): setting `voiceProvider` = `edge` (default) | `kokoro` | `groq` |
  `elevenlabs` | `openai`; voices `groqTtsVoice` (Orpheus `canopylabs/orpheus-v1-english`, default `daniel`),
  `elevenLabsVoiceId` (default George `JBFqnCBsd6RMkjVDRZzb`), `elevenLabsModel` (default `eleven_flash_v2_5`),
  `openaiTtsVoice` (default `onyx`, model `gpt-4o-mini-tts`). Keys from the OS keychain (settings.json as fallback);
  never logged. Requests ask for raw 24 kHz PCM (ElevenLabs `pcm_24000`, OpenAI `pcm`) or WAV (Groq). After a failure
  the voice rests 60 s so later lines go straight to Edge. An API voice without a key, or while offline, is skipped.
- `tts.rs`: `chosen_line()` is tried first for the first sentence of a reply (`speak_streaming`) and for single lines
  (`synthesize_with_fallback`). New `ChunkEngine::Chosen` whose next step on failure is Edge, so one reply never
  switches back up. With a replacement voice chosen, the saved Edge-voice lines ("Ok sir" etc.) are not used, so a
  reply never mixes two voices (they are synthesized in the chosen voice instead — slower than the instant cache).
- `api_keys.rs`: key slots `elevenlabs` and `openai` (shown automatically on Command Hub → API Keys).
- Frontend: `VoiceEngineSection.tsx` + `voiceEngineModel.ts` on Command Hub → Audio: provider cards, a voice field per
  provider, and a status line ("No OpenAI key yet: NEXUS keeps speaking with Edge…" / "Groq speaks first. If it fails,
  NEXUS switches to Edge for that reply.").

## Verify

- Unit: 7 provider tests (defaults, key lookup order, request shapes per API, PCM/WAV decode, 60 s rest per provider,
  readable reasons that never echo a key, Groq terms message), `ChunkEngine::Chosen → Cloud`, Edge-as-choice makes
  no call; frontend 3 model tests. Full lib 3416 passed (same 2 pre-existing wakeword failures as change 202);
  frontend 1258; dead-code, IPC, hygiene, window-opacity gates pass.
- Live (`chosen-voices-live-20261126.json`):
  - **Groq is refused for this account**: HTTP 400 "The model `canopylabs/orpheus-v1-english` requires terms
    acceptance" (in 28–86 ms). The account owner must accept the Orpheus terms in the Groq console; until then NEXUS
    keeps speaking with Edge. Groq voice quality and speed are therefore **not measured**.
  - ElevenLabs and OpenAI with a bad key: "the API key was refused" after 253 ms / 799 ms (no real keys here).
  - Fallback chain: a refused ElevenLabs voice handed the line to Edge after 264 ms; the next line skipped it in
    0 ms (resting); Edge then synthesized the line.

## Not verified

- Any replacement voice actually speaking (no working key for Groq TTS, ElevenLabs or OpenAI on this laptop).
- Kokoro as the chosen voice while online (needs the app's local engine handle; the offline path already used it).
- In the app: the Audio page, captions with estimated timings, the orb with these voices.
- OpenAI: their docs say `gpt-4o-mini-tts` shuts down on 2027-01-06 (Realtime API is the replacement; not built).
