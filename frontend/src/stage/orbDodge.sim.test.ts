import { describe, expect, it } from "vitest";
import { DODGE_START, MAX_DODGE_PX, dodgeBounds, stepDodge, type DodgeBox, type DodgeState } from "./orbDodge";

// Continuous simulation: the same 70 ms tick OrbFrame uses, a cursor moving along a path, invariants checked on every tick.
const TICK = 70;
const box: DodgeBox = { left: 810, width: 301, height: 105, screenW: 1920, screenH: 1080, pos: "top" };

type P = { x: number; y: number };
const lerp = (a: P, b: P, t: number): P => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });

function* path(points: P[], speedPxPerS: number): Generator<P> {
  for (let i = 0; i < points.length - 1; i++) {
    const [a, b] = [points[i], points[i + 1]];
    const dist = Math.hypot(b.x - a.x, b.y - a.y);
    const steps = Math.max(1, Math.round(dist / ((speedPxPerS * TICK) / 1000)));
    for (let s = 1; s <= steps; s++) yield lerp(a, b, s / steps);
  }
}

function run(points: P[], speed: number, hold = 0, b: DodgeBox = box) {
  let st: DodgeState = DODGE_START;
  let now = 0;
  const trace: { st: DodgeState; cur: P }[] = [];
  const feed = (cur: P) => {
    st = stepDodge(st, b, cur, now);
    trace.push({ st, cur });
    now += TICK;
  };
  let last = points[0];
  for (const p of path(points, speed)) {
    feed(p);
    last = p;
  }
  for (let i = 0; i < hold / TICK; i++) feed(last);
  return trace;
}

describe("orb dodge, continuous simulation", () => {
  const { min, max } = dodgeBounds(box);

  it("the orb never ends up under a cursor that approached from the left at any speed", () => {
    for (const speed of [150, 600, 2000, 6000]) {
      const t = run([{ x: 300, y: 40 }, { x: 1000, y: 40 }], speed);
      for (const { st, cur } of t) {
        const left = box.left + st.offset;
        const under = cur.x >= left && cur.x <= left + box.width && cur.y <= box.height;
        // The one allowed overlap is a cursor that went past the orb's range (MAX_DODGE_PX).
        if (st.offset < MAX_DODGE_PX) expect(under, `speed ${speed} cursor ${cur.x}`).toBe(false);
      }
    }
  });

  it("same from the right", () => {
    for (const speed of [150, 600, 2000, 6000]) {
      const t = run([{ x: 1700, y: 40 }, { x: 900, y: 40 }], speed);
      for (const { st, cur } of t) {
        const left = box.left + st.offset;
        if (st.offset > -MAX_DODGE_PX)
          expect(cur.x >= left && cur.x <= left + box.width && cur.y <= box.height, `speed ${speed}`).toBe(false);
      }
    }
  });

  it("offset stays on screen on every tick", () => {
    const t = run([{ x: 0, y: 30 }, { x: 1919, y: 30 }, { x: 0, y: 30 }], 900);
    for (const { st } of t) {
      expect(st.offset).toBeGreaterThanOrEqual(min);
      expect(st.offset).toBeLessThanOrEqual(max);
    }
  });

  it("no jitter: while the cursor stays near, the offset only moves one way", () => {
    const t = run([{ x: 600, y: 40 }, { x: 1000, y: 40 }], 400);
    let prev = 0;
    for (const { st } of t) {
      expect(st.offset).toBeGreaterThanOrEqual(prev);
      prev = st.offset;
    }
  });

  it("a pointer passing under the orb's height (below the bar) does not move it", () => {
    const t = run([{ x: 300, y: 400 }, { x: 1600, y: 400 }], 500);
    expect(t.every(({ st }) => st.side === 0 && st.offset === 0)).toBe(true);
  });

  it("goes home after the cursor leaves, then dodges again on the next visit (10 cycles)", () => {
    let st: DodgeState = DODGE_START;
    let now = 0;
    for (let cycle = 0; cycle < 10; cycle++) {
      for (const p of path([{ x: 500, y: 600 }, { x: 802, y: 40 }], 700)) {
        st = stepDodge(st, box, p, now);
        now += TICK;
      }
      expect(st.side, `cycle ${cycle} dodged`).toBe(1);
      for (const p of path([{ x: 802, y: 40 }, { x: 300, y: 700 }], 700)) {
        st = stepDodge(st, box, p, now);
        now += TICK;
      }
      for (let i = 0; i < 20; i++) {
        st = stepDodge(st, box, { x: 300, y: 700 }, now);
        now += TICK;
      }
      expect(st, `cycle ${cycle} home`).toMatchObject({ offset: 0, side: 0 });
    }
  });

  it("a cursor that stops on the orb's home spot: the orb goes home after a moment and stays (no bounce)", () => {
    const t = run([{ x: 500, y: 40 }, { x: 802, y: 40 }], 500, 30_000);
    const dodgedAt = t.findIndex((x) => x.st.side === 1);
    expect(dodgedAt).toBeGreaterThanOrEqual(0);
    const homeAt = t.findIndex((x, i) => i > dodgedAt && x.st.side === 0);
    expect(homeAt).toBeGreaterThan(dodgedAt);
    expect(t.slice(homeAt).every((x) => x.st.side === 0 && x.st.offset === 0)).toBe(true);
  });

  it("small screens: the orb still never leaves the screen", () => {
    const small: DodgeBox = { left: 340, width: 301, height: 105, screenW: 980, screenH: 700, pos: "top" };
    const b = dodgeBounds(small);
    for (const { st } of run([{ x: 0, y: 20 }, { x: 979, y: 20 }], 500, 0, small)) {
      expect(st.offset).toBeGreaterThanOrEqual(b.min);
      expect(st.offset).toBeLessThanOrEqual(b.max);
    }
  });

  it("goes home within about 0.2 s of the cursor stopping pushing", () => {
    const t = run([{ x: 500, y: 40 }, { x: 830, y: 40 }], 400, 1000);
    const stop = t.findIndex((x, i) => i > 0 && x.cur.x === t[t.length - 1].cur.x);
    const homeAt = t.findIndex((x, i) => i >= stop && x.st.side === 0);
    expect(homeAt).toBeGreaterThan(0);
    expect((homeAt - stop) * TICK).toBeLessThanOrEqual(300);
  });

  it("a cursor that pushes in, then pulls back while still near, does not pull the orb back toward it", () => {
    const t = run([{ x: 500, y: 40 }, { x: 900, y: 40 }, { x: 860, y: 40 }], 400);
    let peak = 0;
    for (const { st } of t) {
      expect(st.offset).toBeGreaterThanOrEqual(peak);
      peak = Math.max(peak, st.offset);
    }
  });

  it("cursor shoves the orb right, then rests over its old spot: the orb comes home and stays", () => {
    const t = run([{ x: 500, y: 40 }, { x: 1000, y: 40 }, { x: 880, y: 40 }], 500, 10_000);
    expect(t[t.length - 1].st.side).toBe(0);
  });

  it("only a small step: the orb ends up within a few pixels of the cursor, not far away", () => {
    const t = run([{ x: 600, y: 40 }, { x: 830, y: 40 }], 300);
    const last = t[t.length - 1];
    const gap = box.left + last.st.offset - last.cur.x;
    expect(gap).toBeGreaterThanOrEqual(0);
    expect(gap).toBeLessThanOrEqual(20);
  });

  it("returns home shortly after the pointer drops just below the bar", () => {
    let st: DodgeState = DODGE_START;
    let now = 0;
    for (const p of path([{ x: 600, y: 40 }, { x: 830, y: 40 }], 300)) { st = stepDodge(st, box, p, now); now += TICK; }
    expect(st.side).toBe(1);
    for (const p of path([{ x: 830, y: 40 }, { x: 830, y: 200 }], 300)) { st = stepDodge(st, box, p, now); now += TICK; }
    for (let i = 0; i < 8; i++) { st = stepDodge(st, box, { x: 830, y: 200 }, now); now += TICK; }
    expect(st).toMatchObject({ offset: 0, side: 0 });
  });

  it("a cursor that keeps going to the screen corner never drags the orb past its range", () => {
    for (const [from, to] of [[{ x: 300, y: 40 }, { x: 1919, y: 40 }], [{ x: 1600, y: 40 }, { x: 0, y: 40 }]]) {
      for (const { st } of run([from, to], 500)) expect(Math.abs(st.offset)).toBeLessThanOrEqual(MAX_DODGE_PX);
    }
  });

  it("after the cursor runs on to the corner, the orb returns home", () => {
    let st: DodgeState = DODGE_START;
    let now = 0;
    let peak = 0;
    for (const p of path([{ x: 300, y: 40 }, { x: 1900, y: 40 }], 600)) {
      st = stepDodge(st, box, p, now);
      now += TICK;
      peak = Math.max(peak, st.offset);
    }
    expect(peak).toBeGreaterThan(0);
    expect(peak).toBeLessThanOrEqual(MAX_DODGE_PX);
    for (let i = 0; i < 10; i++) { st = stepDodge(st, box, { x: 1900, y: 40 }, now); now += TICK; }
    expect(st).toMatchObject({ offset: 0, side: 0 });
  });

  it("returns home when the pointer moves a short way sideways, off the orb", () => {
    let st: DodgeState = DODGE_START;
    let now = 0;
    for (const p of path([{ x: 600, y: 40 }, { x: 830, y: 40 }], 300)) { st = stepDodge(st, box, p, now); now += TICK; }
    for (const p of path([{ x: 830, y: 40 }, { x: 760, y: 40 }], 300)) { st = stepDodge(st, box, p, now); now += TICK; }
    for (let i = 0; i < 8; i++) { st = stepDodge(st, box, { x: 760, y: 40 }, now); now += TICK; }
    expect(st).toMatchObject({ offset: 0, side: 0 });
  });
});
