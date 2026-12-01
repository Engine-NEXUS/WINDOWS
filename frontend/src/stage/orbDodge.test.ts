import { describe, expect, it } from "vitest";
import { CLEAR_PX, DODGE_START, RETURN_DELAY_MS, dodgeBounds, stepDodge, type DodgeBox } from "./orbDodge";

const box: DodgeBox = { left: 810, width: 301, height: 105, screenW: 1920, screenH: 1080, pos: "top" };

describe("orb dodge", () => {
  it("stays home while the cursor is far away", () => {
    const s = stepDodge(DODGE_START, box, { x: 100, y: 600 }, 0);
    expect(s).toMatchObject({ offset: 0, side: 0 });
  });

  it("stays home when the cursor is level with the orb but far to the side", () => {
    expect(stepDodge(DODGE_START, box, { x: 300, y: 40 }, 0).side).toBe(0);
  });

  it("steps right, away from a cursor coming in from the left", () => {
    const s = stepDodge(DODGE_START, box, { x: 802, y: 40 }, 0);
    expect(s.side).toBe(1);
    expect(box.left + s.offset).toBeGreaterThanOrEqual(802 + CLEAR_PX);
  });

  it("steps left, away from a cursor coming in from the right", () => {
    const s = stepDodge(DODGE_START, box, { x: 1118, y: 40 }, 0);
    expect(s.side).toBe(-1);
    expect(box.left + s.offset + box.width).toBeLessThanOrEqual(1118 - CLEAR_PX);
  });

  it("keeps the side while the cursor pushes and never moves back toward it", () => {
    let s = stepDodge(DODGE_START, box, { x: 802, y: 40 }, 0);
    const first = s.offset;
    s = stepDodge(s, box, { x: 1000, y: 40 }, 16);
    expect(s.side).toBe(1);
    expect(s.offset).toBeGreaterThanOrEqual(first);
  });

  it("never leaves the screen", () => {
    let s = DODGE_START;
    for (let x = 700; x < 1900; x += 40) s = stepDodge(s, box, { x, y: 30 }, x);
    const { min, max } = dodgeBounds(box);
    expect(s.offset).toBeLessThanOrEqual(max);
    expect(s.offset).toBeGreaterThanOrEqual(min);
  });

  it("does not return while the cursor still rests at the orb's home spot", () => {
    let s = stepDodge(DODGE_START, box, { x: 802, y: 40 }, 0);
    s = stepDodge(s, box, { x: 802, y: 40 }, RETURN_DELAY_MS * 5);
    expect(s.side).toBe(1);
  });

  it("returns home once the cursor has been gone long enough, not before", () => {
    let s = stepDodge(DODGE_START, box, { x: 802, y: 40 }, 0);
    s = stepDodge(s, box, { x: 200, y: 700 }, 1000);
    expect(s.side).toBe(1);
    s = stepDodge(s, box, { x: 200, y: 700 }, 1000 + RETURN_DELAY_MS - 1);
    expect(s.side).toBe(1);
    s = stepDodge(s, box, { x: 200, y: 700 }, 1000 + RETURN_DELAY_MS);
    expect(s).toMatchObject({ offset: 0, side: 0 });
  });

  it("works for a bottom orb", () => {
    const b: DodgeBox = { ...box, pos: "bottom" };
    expect(stepDodge(DODGE_START, b, { x: 1118, y: 1060 }, 0).side).toBe(-1);
    expect(stepDodge(DODGE_START, b, { x: 1118, y: 40 }, 0).side).toBe(0);
  });

  it("treats an unknown cursor as far away", () => {
    expect(stepDodge(DODGE_START, box, null, 0)).toMatchObject({ offset: 0, side: 0 });
  });
});
