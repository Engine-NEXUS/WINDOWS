// Change 204: which voice speaks for NEXUS. Edge is the default; any other choice speaks first and falls back
// to Edge when it fails (then the local voice offline, then the Windows voice). Pure, unit-tested.

export type VoiceProvider = "edge" | "kokoro" | "groq" | "elevenlabs" | "openai";

export interface ProviderInfo {
  key: VoiceProvider;
  icon: string;
  title: string;
  desc: string;
  /** api_keys service this provider needs, if any */
  keyService?: string;
}

export const PROVIDERS: ProviderInfo[] = [
  { key: "edge", icon: "☁️", title: "Edge (default)", desc: "Free Microsoft voice, no key. Your persona above." },
  { key: "kokoro", icon: "💻", title: "Local voice", desc: "Kokoro on this laptop. Works offline; slower, ~350 MB RAM." },
  { key: "groq", icon: "⚡", title: "Groq", desc: "Orpheus voices with your Groq key. Accept the Orpheus terms in the Groq console first.", keyService: "groq" },
  { key: "elevenlabs", icon: "🎙️", title: "ElevenLabs", desc: "Premium voices with your own key.", keyService: "elevenlabs" },
  { key: "openai", icon: "🔊", title: "OpenAI", desc: "OpenAI voices with your own key (model retires 6 Jan 2027).", keyService: "openai" },
];

export const GROQ_VOICES = ["daniel", "troy", "austin", "autumn", "diana", "hannah"];
export const OPENAI_VOICES = ["onyx", "alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "sage", "shimmer", "verse"];
export const ELEVENLABS_MODELS = ["eleven_flash_v2_5", "eleven_turbo_v2_5", "eleven_multilingual_v2"];
export const DEFAULT_ELEVENLABS_VOICE = "JBFqnCBsd6RMkjVDRZzb";

export function normalizeProvider(value: string | undefined): VoiceProvider {
  const v = (value ?? "").trim().toLowerCase();
  return (PROVIDERS.find((p) => p.key === v)?.key ?? "edge") as VoiceProvider;
}

/** What the section says under the cards: whether the choice will actually be used. */
export function providerStatus(provider: VoiceProvider, keysPresent: ReadonlySet<string>): { ready: boolean; text: string } {
  if (provider === "edge") return { ready: true, text: "NEXUS speaks with Edge." };
  const info = PROVIDERS.find((p) => p.key === provider)!;
  if (info.keyService && !keysPresent.has(info.keyService)) {
    return {
      ready: false,
      text: `No ${info.title} key yet: NEXUS keeps speaking with Edge. Add the key in API Keys.`,
    };
  }
  return {
    ready: true,
    text: `${info.title} speaks first. If it fails, NEXUS switches to Edge for that reply.`,
  };
}
