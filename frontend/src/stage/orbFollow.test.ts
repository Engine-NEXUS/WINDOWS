import { describe, expect, it } from "vitest";
import { getOrbFollow, placeReceipt, setOrbFollow, subscribeOrbFollow, type OrbFollow } from "./orbFollow";

const orb = (p: Partial<OrbFollow> = {}): OrbFollow => ({ shown: true, top: true, reach: 109, dodge: 0, ...p });

describe("receipt follows the orb", () => {
  it("hangs at its normal slot under a top orb", () => {
    expect(placeReceipt(orb(), true, 118, 90)).toEqual({ y: 118, dx: 0, leave: false });
  });

  it("is pushed below a taller capsule", () => {
    expect(placeReceipt(orb({ reach: 160 }), true, 118, 90).y).toBe(168);
  });

  it("steps sideways with the orb", () => {
    expect(placeReceipt(orb({ dodge: -120 }), true, 118, 90).dx).toBe(-120);
  });

  it("goes up and away when the orb closes", () => {
    const p = placeReceipt(orb({ shown: false, reach: 0 }), true, 118, 90);
    expect(p.leave).toBe(true);
    expect(p.y).toBeLessThan(-90);
  });

  it("a receipt that came with no orb on screen is not tied to it", () => {
    expect(placeReceipt(orb({ shown: false }), false, 118, 90)).toEqual({ y: 118, dx: 0, leave: false });
  });

  it("a bottom orb does not move the card", () => {
    expect(placeReceipt(orb({ top: false, dodge: 50 }), true, 118, 90)).toEqual({ y: 118, dx: 0, leave: false });
  });

  it("the store tells listeners only about real changes", () => {
    let n = 0;
    const off = subscribeOrbFollow(() => n++);
    setOrbFollow({ shown: true, reach: 109 });
    setOrbFollow({ shown: true, reach: 109 });
    setOrbFollow({ dodge: 12 });
    off();
    expect(n).toBe(2);
    expect(getOrbFollow().dodge).toBe(12);
  });
});
