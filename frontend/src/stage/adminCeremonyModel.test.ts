import { describe, expect, it } from "vitest";
import { HOLD_MS, TICKS, nextState, panelPlacement, tickPositions } from "./adminCeremonyModel";

describe("admin ceremony model", () => {
  it("maps known phases and hides on anything else", () => {
    expect(nextState("hidden", "scanning")).toBe("scanning");
    expect(nextState("scanning", "pass")).toBe("pass");
    expect(nextState("scanning", "fail")).toBe("fail");
    expect(nextState("pass", "voice_only")).toBe("hidden");
  });
  it("has a full ring of ticks", () => {
    expect(tickPositions()).toHaveLength(TICKS);
  });
  it("centres under the capsule and respects scaling", () => {
    expect(panelPlacement({ x: 800, y: 0, w: 300, h: 100 }, 1)).toEqual({ left: 835, top: 116 });
    expect(panelPlacement({ x: 1600, y: 0, w: 600, h: 200 }, 2)).toEqual({ left: 835, top: 116 });
  });
  it("a failure leaves faster than a success", () => {
    expect(HOLD_MS.fail).toBeLessThan(HOLD_MS.pass);
  });
});
