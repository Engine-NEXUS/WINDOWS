import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { NOT_TYPED_SHOWN_MS } from "./NotTypedCard";

// A clickable card on the full-screen stage must never leave a dead area behind: it has blocked clicks before.
// Source-scan test, like the orb hitbox ones.
describe("not typed card", () => {
  const card = readFileSync(new URL("./NotTypedCard.tsx", import.meta.url), "utf8");
  const stage = readFileSync(new URL("./main.tsx", import.meta.url), "utf8");
  const css = readFileSync(new URL("./ghost.css", import.meta.url), "utf8");

  it("leaves the screen before the stage's own hitbox expiry", () => {
    expect(NOT_TYPED_SHOWN_MS).toBeLessThan(60_000);
  });

  it("registers its own hitbox and clears it when it goes", () => {
    expect(card).toContain('invoke("stage_set_hitboxes", { source: HITBOX_SOURCE, rects })');
    expect(card).toContain("setHitbox([rect]);");
    expect(card).toContain("return () => setHitbox([]);");
  });

  it("is mounted on the stage and is the only part that takes the mouse", () => {
    expect(stage).toContain("<NotTypedCard />");
    const rule = css.slice(css.indexOf(".not-typed-card {"), css.indexOf("}", css.indexOf(".not-typed-card {")));
    expect(rule).toContain("pointer-events: auto");
  });
});
