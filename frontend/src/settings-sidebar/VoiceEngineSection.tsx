// Change 204: choose the voice that speaks for NEXUS. Edge is the default; any other choice speaks first and
// NEXUS switches to Edge whenever it fails.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { OptionCard } from "../theme/OptionCard";
import {
  DEFAULT_ELEVENLABS_VOICE,
  ELEVENLABS_MODELS,
  GROQ_VOICES,
  OPENAI_VOICES,
  PROVIDERS,
  normalizeProvider,
  providerStatus,
} from "./voiceEngineModel";

export type VoiceEngineKey = "voiceProvider" | "groqTtsVoice" | "elevenLabsVoiceId" | "elevenLabsModel" | "openaiTtsVoice";

interface Props {
  settings: Partial<Record<VoiceEngineKey, string>>;
  update: (key: VoiceEngineKey, value: string) => void;
}

export function VoiceEngineSection({ settings, update }: Props) {
  const provider = normalizeProvider(settings.voiceProvider);
  const [keys, setKeys] = useState<Set<string>>(new Set());

  useEffect(() => {
    invoke<{ service: string; has_key: boolean }[]>("api_keys_list")
      .then((rows) => setKeys(new Set(rows.filter((r) => r.has_key).map((r) => r.service))))
      .catch(() => {});
  }, [provider]);

  const status = providerStatus(provider, keys);

  return (
    <div className="settings-section">
      <div className="settings-section-title">Voice Engine</div>
      <div className="setting-desc" style={{ marginBottom: 12 }}>
        Who speaks for NEXUS. If your choice fails, NEXUS switches to Edge for that reply.
      </div>
      <div className="nx-options-grid">
        {PROVIDERS.map((p) => (
          <OptionCard
            key={p.key}
            icon={p.icon}
            title={p.title}
            desc={p.desc}
            selected={provider === p.key}
            onClick={() => update("voiceProvider", p.key)}
          />
        ))}
      </div>

      {provider === "groq" && (
        <div className="setting-row">
          <div>
            <div className="setting-label">Groq voice</div>
            <div className="setting-desc">Orpheus (English)</div>
          </div>
          <div className="setting-control">
            <select className="settings-input" value={settings.groqTtsVoice ?? "daniel"} onChange={(e) => update("groqTtsVoice", e.target.value)}>
              {GROQ_VOICES.map((v) => (
                <option key={v} value={v}>{v}</option>
              ))}
            </select>
          </div>
        </div>
      )}

      {provider === "elevenlabs" && (
        <>
          <div className="setting-row">
            <div>
              <div className="setting-label">Voice ID</div>
              <div className="setting-desc">From your ElevenLabs voice library</div>
            </div>
            <div className="setting-control">
              <input
                className="settings-input"
                value={settings.elevenLabsVoiceId ?? DEFAULT_ELEVENLABS_VOICE}
                onChange={(e) => update("elevenLabsVoiceId", e.target.value.trim())}
                spellCheck={false}
              />
            </div>
          </div>
          <div className="setting-row">
            <div>
              <div className="setting-label">Model</div>
              <div className="setting-desc">Flash is the fastest</div>
            </div>
            <div className="setting-control">
              <select className="settings-input" value={settings.elevenLabsModel ?? ELEVENLABS_MODELS[0]} onChange={(e) => update("elevenLabsModel", e.target.value)}>
                {ELEVENLABS_MODELS.map((m) => (
                  <option key={m} value={m}>{m}</option>
                ))}
              </select>
            </div>
          </div>
        </>
      )}

      {provider === "openai" && (
        <div className="setting-row">
          <div>
            <div className="setting-label">OpenAI voice</div>
            <div className="setting-desc">gpt-4o-mini-tts</div>
          </div>
          <div className="setting-control">
            <select className="settings-input" value={settings.openaiTtsVoice ?? "onyx"} onChange={(e) => update("openaiTtsVoice", e.target.value)}>
              {OPENAI_VOICES.map((v) => (
                <option key={v} value={v}>{v}</option>
              ))}
            </select>
          </div>
        </div>
      )}

      <div className={`setting-desc ${status.ready ? "" : "setting-desc--warn"}`} style={{ marginTop: 8 }} role="status">
        {status.text}
      </div>
    </div>
  );
}
