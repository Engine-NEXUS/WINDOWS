//! The voice the owner chose to replace Edge (change 204).
//!
//! Setting `voiceProvider`: `edge` (default) | `kokoro` | `groq` | `elevenlabs` | `openai`. The chosen voice speaks
//! first; when it fails (no key, HTTP error, timeout, offline), NEXUS speaks with Edge, then the local Kokoro voice
//! offline, then the Windows voice — the existing order (`tts::ChunkEngine`). One voice per reply: a reply that
//! started on Edge never switches back up to the chosen voice.
//!
//! Voices: `groqTtsVoice` (Orpheus, default `daniel`), `elevenLabsVoiceId` (default George), `elevenLabsModel`
//! (default `eleven_flash_v2_5`), `openaiTtsVoice` (default `onyx`). Keys live in the OS keychain like every other
//! API key (Command Hub > API Keys); a key in settings.json is read as a fallback.
//!
//! The API calls ask for raw 16-bit PCM (ElevenLabs `pcm_24000`, OpenAI `pcm`, 24 kHz mono) or WAV (Groq) so no MP3
//! decode is needed. These voices report no word timings, so captions use evenly spread estimates.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoiceProvider {
    Edge,
    Kokoro,
    Groq,
    ElevenLabs,
    OpenAi,
}

impl VoiceProvider {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "kokoro" | "local" => Self::Kokoro,
            "groq" | "orpheus" => Self::Groq,
            "elevenlabs" | "eleven_labs" | "eleven" => Self::ElevenLabs,
            "openai" | "open_ai" => Self::OpenAi,
            _ => Self::Edge,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Edge => "Edge",
            Self::Kokoro => "the local Kokoro voice",
            Self::Groq => "Groq",
            Self::ElevenLabs => "ElevenLabs",
            Self::OpenAi => "OpenAI",
        }
    }

    /// The `api_keys` service this provider needs (`None` = no key).
    pub fn key_service(self) -> Option<&'static str> {
        match self {
            Self::Groq => Some("groq"),
            Self::ElevenLabs => Some("elevenlabs"),
            Self::OpenAi => Some("openai"),
            Self::Edge | Self::Kokoro => None,
        }
    }

    fn settings_key_field(self) -> Option<&'static str> {
        match self {
            Self::Groq => Some("groqApiKey"),
            Self::ElevenLabs => Some("elevenLabsApiKey"),
            Self::OpenAi => Some("openaiApiKey"),
            Self::Edge | Self::Kokoro => None,
        }
    }

    /// Needs the network (a cloud API).
    pub fn is_cloud_api(self) -> bool {
        self.key_service().is_some()
    }
}

pub const DEFAULT_GROQ_VOICE: &str = "daniel";
pub const GROQ_TTS_MODEL: &str = "canopylabs/orpheus-v1-english";
/// "George" — a premade voice listed in ElevenLabs' own quickstart.
pub const DEFAULT_ELEVENLABS_VOICE: &str = "JBFqnCBsd6RMkjVDRZzb";
pub const DEFAULT_ELEVENLABS_MODEL: &str = "eleven_flash_v2_5";
pub const DEFAULT_OPENAI_VOICE: &str = "onyx";
/// Deprecated by OpenAI with a shutdown date of 2027-01-06 (their docs, checked 2026-11-25).
pub const OPENAI_TTS_MODEL: &str = "gpt-4o-mini-tts";

/// The owner's choice, read from settings.json.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceChoice {
    pub provider: VoiceProvider,
    pub voice: String,
    pub model: String,
    /// The API key, when the provider needs one and it was found. Never logged.
    pub key: Option<String>,
}

impl VoiceChoice {
    pub fn edge() -> Self {
        Self { provider: VoiceProvider::Edge, voice: String::new(), model: String::new(), key: None }
    }

    /// Will this choice be tried before Edge? (Edge itself, or an API voice without a key, is not.)
    pub fn replaces_edge(&self) -> bool {
        match self.provider {
            VoiceProvider::Edge => false,
            VoiceProvider::Kokoro => true,
            _ => self.key.as_deref().is_some_and(|k| !k.trim().is_empty()),
        }
    }
}

/// Pure: the choice described by a settings.json value; `keychain` looks a key up by service.
pub fn choice_from_settings(json: &serde_json::Value, keychain: impl Fn(&str) -> Option<String>) -> VoiceChoice {
    let s = |k: &str| json.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    let provider = VoiceProvider::parse(&s("voiceProvider").unwrap_or_default());
    let (voice, model) = match provider {
        VoiceProvider::Groq => (s("groqTtsVoice").unwrap_or_else(|| DEFAULT_GROQ_VOICE.into()), GROQ_TTS_MODEL.into()),
        VoiceProvider::ElevenLabs => (
            s("elevenLabsVoiceId").unwrap_or_else(|| DEFAULT_ELEVENLABS_VOICE.into()),
            s("elevenLabsModel").unwrap_or_else(|| DEFAULT_ELEVENLABS_MODEL.into()),
        ),
        VoiceProvider::OpenAi => (s("openaiTtsVoice").unwrap_or_else(|| DEFAULT_OPENAI_VOICE.into()), OPENAI_TTS_MODEL.into()),
        VoiceProvider::Edge | VoiceProvider::Kokoro => (String::new(), String::new()),
    };
    let key = provider.key_service().and_then(|svc| {
        keychain(svc)
            .filter(|k| !k.trim().is_empty())
            .or_else(|| provider.settings_key_field().and_then(|f| s(f)))
    });
    VoiceChoice { provider, voice, model, key }
}

// ─── Current choice (refreshed by speak_text, read by the synthesis paths that have no app handle) ──────

static CURRENT: std::sync::Mutex<Option<VoiceChoice>> = std::sync::Mutex::new(None);

pub fn refresh<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    let json = app
        .path()
        .app_data_dir()
        .ok()
        .and_then(|d| std::fs::read_to_string(d.join("settings.json")).ok())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .unwrap_or_default();
    let choice = choice_from_settings(&json, crate::auth_vault::get_api_key);
    if let Ok(mut g) = CURRENT.lock() {
        *g = Some(choice);
    }
}

#[cfg(test)]
pub fn set_current_for_test(choice: VoiceChoice) {
    *CURRENT.lock().unwrap() = Some(choice);
}

pub fn current() -> VoiceChoice {
    CURRENT.lock().ok().and_then(|g| g.clone()).unwrap_or_else(VoiceChoice::edge)
}

// ─── Short cool-down after a failure (so a dead key does not delay every line) ───────────────────────────

const COOLDOWN: Duration = Duration::from_secs(60);
static FAILED_AT: std::sync::Mutex<Option<(VoiceProvider, Instant)>> = std::sync::Mutex::new(None);

/// Pure: is `provider` still cooling down after a failure at `failed`?
pub fn cooling_down(failed: Option<(VoiceProvider, Instant)>, provider: VoiceProvider, now: Instant) -> bool {
    matches!(failed, Some((p, at)) if p == provider && now.saturating_duration_since(at) < COOLDOWN)
}

pub fn note_failed(provider: VoiceProvider, why: &str) {
    tracing::warn!("[TTS] chosen voice {} failed ({why}); speaking with Edge", provider.label());
    if let Ok(mut g) = FAILED_AT.lock() {
        *g = Some((provider, Instant::now()));
    }
}

pub fn note_ok(provider: VoiceProvider) {
    if let Ok(mut g) = FAILED_AT.lock() {
        if g.is_some_and(|(p, _)| p == provider) {
            *g = None;
        }
    }
}

/// Should this line try the chosen voice first? (Set, has what it needs, not cooling down, online if cloud.)
pub fn should_try(choice: &VoiceChoice, network_up: bool) -> bool {
    choice.replaces_edge()
        && (!choice.provider.is_cloud_api() || network_up)
        && !cooling_down(FAILED_AT.lock().ok().and_then(|g| *g), choice.provider, Instant::now())
}

// ─── API calls ───────────────────────────────────────────────────────────────────────────────────────────

/// Pure: (url, headers, JSON body) for one line. Headers never include the key in logs.
pub fn build_request(choice: &VoiceChoice, text: &str) -> Option<(String, Vec<(&'static str, String)>, serde_json::Value)> {
    let key = choice.key.clone()?;
    Some(match choice.provider {
        VoiceProvider::Groq => (
            "https://api.groq.com/openai/v1/audio/speech".to_string(),
            vec![("Authorization", format!("Bearer {key}"))],
            serde_json::json!({ "model": choice.model, "voice": choice.voice, "input": text, "response_format": "wav" }),
        ),
        VoiceProvider::ElevenLabs => (
            format!("https://api.elevenlabs.io/v1/text-to-speech/{}?output_format=pcm_24000", choice.voice),
            vec![("xi-api-key", key)],
            serde_json::json!({ "text": text, "model_id": choice.model }),
        ),
        VoiceProvider::OpenAi => (
            "https://api.openai.com/v1/audio/speech".to_string(),
            vec![("Authorization", format!("Bearer {key}"))],
            serde_json::json!({ "model": choice.model, "voice": choice.voice, "input": text, "response_format": "pcm" }),
        ),
        VoiceProvider::Edge | VoiceProvider::Kokoro => return None,
    })
}

/// Pure: raw little-endian 16-bit mono PCM to f32.
pub fn pcm16_to_f32(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
}

/// Pure: decode a provider's audio body to (samples, sample_rate).
pub fn decode_body(provider: VoiceProvider, body: &[u8]) -> Result<(Vec<f32>, u32), String> {
    let (samples, sr) = match provider {
        VoiceProvider::Groq => crate::tts_wav::decode_wav(body).ok_or("Groq sent audio that is not a 16-bit WAV")?,
        _ => (pcm16_to_f32(body), 24_000),
    };
    if samples.is_empty() {
        return Err("no audio in the response".into());
    }
    Ok((samples, sr))
}

/// Pure: a readable reason for an HTTP failure (never echoes the key).
pub fn http_reason(status: u16, body: &str) -> String {
    // Groq (live 2026-11-26): `HTTP 400 … requires terms acceptance` until the account accepts the Orpheus terms.
    if body.contains("terms acceptance") {
        return "the account must accept this voice model's terms first (Groq: console.groq.com)".into();
    }
    match status {
        401 | 403 => "the API key was refused".into(),
        402 => "the account has no credit or quota left".into(),
        404 => "the voice or model was not found".into(),
        429 => "rate limit or quota reached".into(),
        _ => format!("HTTP {status}: {}", body.chars().take(160).collect::<String>()),
    }
}

static CLIENT: once_cell::sync::Lazy<reqwest::Client> = once_cell::sync::Lazy::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap_or_default()
});

/// Synthesize one line with an API voice. Returns (samples, sample_rate, caption with estimated word timings).
pub async fn synthesize_api(choice: &VoiceChoice, text: &str) -> Result<(Vec<f32>, u32, crate::tts::CaptionTrack), String> {
    let (url, headers, body) = build_request(choice, text).ok_or("no API key for the chosen voice")?;
    let mut req = CLIENT.post(&url).header("Content-Type", "application/json").json(&body);
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let resp = req.send().await.map_err(|e| format!("request failed: {}", e.without_url()))?;
    let status = resp.status().as_u16();
    let bytes = resp.bytes().await.map_err(|e| format!("reading audio failed: {}", e.without_url()))?;
    if !(200..300).contains(&status) {
        return Err(http_reason(status, &String::from_utf8_lossy(&bytes)));
    }
    let (samples, sr) = decode_body(choice.provider, &bytes)?;
    let total_ms = samples.len() as u64 * 1000 / (sr as u64).max(1);
    let words = crate::tts::estimate_words(text, total_ms);
    let envelope = crate::tts::compute_envelope(&samples, sr, crate::tts::ENVELOPE_FRAME_MS);
    Ok((
        samples,
        sr,
        crate::tts::CaptionTrack {
            words,
            total_ms,
            estimated: true,
            envelope,
            frame_ms: crate::tts::ENVELOPE_FRAME_MS,
            envelope_start_ms: 0,
            system: false,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(v: serde_json::Value) -> serde_json::Value {
        v
    }

    #[test]
    fn edge_is_the_default_and_unknown_names_mean_edge() {
        let c = choice_from_settings(&settings(serde_json::json!({})), |_| None);
        assert_eq!(c.provider, VoiceProvider::Edge);
        assert!(!c.replaces_edge());
        assert_eq!(VoiceProvider::parse("something"), VoiceProvider::Edge);
        assert_eq!(VoiceProvider::parse(" ElevenLabs "), VoiceProvider::ElevenLabs);
        assert_eq!(VoiceProvider::parse("local"), VoiceProvider::Kokoro);
    }

    #[test]
    fn an_api_voice_without_a_key_is_not_tried() {
        let c = choice_from_settings(&settings(serde_json::json!({ "voiceProvider": "openai" })), |_| None);
        assert_eq!(c.provider, VoiceProvider::OpenAi);
        assert!(!c.replaces_edge(), "no key: Edge speaks");
        let kokoro = choice_from_settings(&settings(serde_json::json!({ "voiceProvider": "kokoro" })), |_| None);
        assert!(kokoro.replaces_edge(), "the local voice needs no key");
    }

    #[test]
    fn keychain_key_wins_over_settings_and_defaults_fill_the_voice() {
        let json = serde_json::json!({ "voiceProvider": "elevenlabs", "elevenLabsApiKey": "from-settings" });
        let c = choice_from_settings(&json, |svc| (svc == "elevenlabs").then(|| "from-keychain".to_string()));
        assert_eq!(c.key.as_deref(), Some("from-keychain"));
        assert_eq!(c.voice, DEFAULT_ELEVENLABS_VOICE);
        assert_eq!(c.model, DEFAULT_ELEVENLABS_MODEL);
        let c = choice_from_settings(&json, |_| None);
        assert_eq!(c.key.as_deref(), Some("from-settings"));
        let g = choice_from_settings(&serde_json::json!({ "voiceProvider": "groq", "groqTtsVoice": "troy" }), |_| Some("k".into()));
        assert_eq!((g.voice.as_str(), g.model.as_str()), ("troy", GROQ_TTS_MODEL));
    }

    #[test]
    fn requests_match_each_providers_api() {
        let mk = |p, voice: &str, model: &str| VoiceChoice { provider: p, voice: voice.into(), model: model.into(), key: Some("KEY".into()) };
        let (url, h, body) = build_request(&mk(VoiceProvider::Groq, "daniel", GROQ_TTS_MODEL), "Hi.").unwrap();
        assert_eq!(url, "https://api.groq.com/openai/v1/audio/speech");
        assert_eq!(h, vec![("Authorization", "Bearer KEY".to_string())]);
        assert_eq!(body["response_format"], "wav");
        assert_eq!(body["model"], GROQ_TTS_MODEL);
        let (url, h, body) = build_request(&mk(VoiceProvider::ElevenLabs, "VOICE", "eleven_flash_v2_5"), "Hi.").unwrap();
        assert_eq!(url, "https://api.elevenlabs.io/v1/text-to-speech/VOICE?output_format=pcm_24000");
        assert_eq!(h, vec![("xi-api-key", "KEY".to_string())]);
        assert_eq!(body["model_id"], "eleven_flash_v2_5");
        let (_, _, body) = build_request(&mk(VoiceProvider::OpenAi, "onyx", OPENAI_TTS_MODEL), "Hi.").unwrap();
        assert_eq!((body["voice"].as_str(), body["response_format"].as_str()), (Some("onyx"), Some("pcm")));
        assert!(build_request(&VoiceChoice::edge(), "Hi.").is_none());
    }

    #[test]
    fn audio_bodies_decode_and_empty_ones_are_errors() {
        let pcm: Vec<u8> = [0i16, 16384, -16384].iter().flat_map(|s| s.to_le_bytes()).collect();
        let (s, sr) = decode_body(VoiceProvider::OpenAi, &pcm).unwrap();
        assert_eq!(sr, 24_000);
        assert_eq!(s, vec![0.0, 0.5, -0.5]);
        let wav = crate::tts_wav::encode_wav_i16(&[0.25; 100], 48_000);
        let (s, sr) = decode_body(VoiceProvider::Groq, &wav).unwrap();
        assert_eq!((s.len(), sr), (100, 48_000));
        assert!(decode_body(VoiceProvider::ElevenLabs, &[]).is_err());
        assert!(decode_body(VoiceProvider::Groq, b"not a wav").is_err());
    }

    #[test]
    fn a_failed_voice_rests_for_a_minute_and_only_that_voice() {
        let t = Instant::now();
        let failed = Some((VoiceProvider::ElevenLabs, t));
        assert!(cooling_down(failed, VoiceProvider::ElevenLabs, t + Duration::from_secs(10)));
        assert!(!cooling_down(failed, VoiceProvider::ElevenLabs, t + Duration::from_secs(61)));
        assert!(!cooling_down(failed, VoiceProvider::OpenAi, t), "another provider is not affected");
        assert!(!cooling_down(None, VoiceProvider::OpenAi, t));
    }

    #[test]
    fn failure_reasons_are_readable_and_never_echo_a_key() {
        assert_eq!(http_reason(401, "bad key sk-123"), "the API key was refused");
        assert_eq!(http_reason(429, ""), "rate limit or quota reached");
        assert!(http_reason(500, &"x".repeat(500)).len() < 200);
        let groq = r#"{"error":{"message":"The model `canopylabs/orpheus-v1-english` requires terms acceptance."}}"#;
        assert!(http_reason(400, groq).contains("accept this voice model's terms"));
    }
}
