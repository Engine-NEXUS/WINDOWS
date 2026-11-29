import { describe, expect, it } from "vitest";
import { normalizeProvider, providerStatus } from "./voiceEngineModel";

describe("voice engine choice (change 204)", () => {
  it("defaults to Edge for missing or unknown values", () => {
    expect(normalizeProvider(undefined)).toBe("edge");
    expect(normalizeProvider("nonsense")).toBe("edge");
    expect(normalizeProvider(" ElevenLabs ")).toBe("elevenlabs");
  });

  it("says Edge keeps speaking when the chosen API voice has no key", () => {
    const s = providerStatus("openai", new Set(["groq"]));
    expect(s.ready).toBe(false);
    expect(s.text).toContain("keeps speaking with Edge");
  });

  it("says the chosen voice speaks first and falls back to Edge", () => {
    expect(providerStatus("groq", new Set(["groq"]))).toEqual({
      ready: true,
      text: "Groq speaks first. If it fails, NEXUS switches to Edge for that reply.",
    });
    expect(providerStatus("kokoro", new Set()).ready).toBe(true);
    expect(providerStatus("edge", new Set()).text).toBe("NEXUS speaks with Edge.");
  });
});
