import { describe, expect, it } from "vitest";
import { DODGE_START, stepDodge, type DodgeBox, type DodgeState } from "./orbDodge";

const TICK = 70;
let seed = 12345;
const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296);

function simulate(box: DodgeBox, waypoints: { x: number; y: number }[], speed: number, parkAt: { x: number; y: number }) {
  let st: DodgeState = DODGE_START;
  let now = 0;
  const feed = (c: { x: number; y: number }) => { st = stepDodge(st, box, c, now); now += TICK; };
  let cur = waypoints[0];
  for (const w of waypoints) {
    const d = Math.hypot(w.x - cur.x, w.y - cur.y);
    const n = Math.max(1, Math.round(d / ((speed * TICK) / 1000)));
    for (let i = 1; i <= n; i++) feed({ x: cur.x + ((w.x - cur.x) * i) / n, y: cur.y + ((w.y - cur.y) * i) / n });
    cur = w;
  }
  const d = Math.hypot(parkAt.x - cur.x, parkAt.y - cur.y);
  const n = Math.max(1, Math.round(d / ((speed * TICK) / 1000)));
  for (let i = 1; i <= n; i++) feed({ x: cur.x + ((parkAt.x - cur.x) * i) / n, y: cur.y + ((parkAt.y - cur.y) * i) / n });
  for (let i = 0; i < 20; i++) feed(parkAt); // 1.4 s resting there
  return st;
}

describe("orb dodge fuzz: park far from the orb -> it is always home", () => {
  for (const pos of ["top", "bottom"] as const) {
    it(`random wandering then parking away (${pos})`, () => {
      const box: DodgeBox = { left: 810, width: 301, height: 105, screenW: 1920, screenH: 1080, pos };
      const bad: string[] = [];
      for (let k = 0; k < 4000; k++) {
        const wps = Array.from({ length: 1 + Math.floor(rnd() * 6) }, () => ({
          x: rnd() * 1920,
          y: pos === "top" ? rnd() * 300 : 1080 - rnd() * 300,
        }));
        // Park anywhere outside the home zone + margin and outside the dodge range.
        const parkX = rnd() < 0.5 ? rnd() * 790 : 1130 + rnd() * 789; // anywhere clear of the home zone, even on the displaced orb
        const parkY = pos === "top" ? rnd() * 400 : 1080 - rnd() * 400;
        const st = simulate(box, wps, 100 + rnd() * 3000, { x: parkX, y: parkY });
        if (st.side !== 0 || st.offset !== 0) bad.push(JSON.stringify({ wps, park: [parkX, parkY], st }));
      }
      expect(bad.slice(0, 3), `${bad.length} stuck`).toEqual([]);
    });
  }
});

describe("the reported case: pushed to one side, cursor keeps going the same way", () => {
  const box: DodgeBox = { left: 810, width: 301, height: 105, screenW: 1920, screenH: 1080, pos: "top" };
  it("from the right, then resting further left on the displaced orb: home", () => {
    for (const rest of [790, 740, 700, 690]) {
      expect(simulate(box, [{ x: 1800, y: 40 }], 400, { x: rest, y: 40 }), `rest ${rest}`).toMatchObject({ offset: 0, side: 0 });
    }
  });
  it("from the left, then resting further right on the displaced orb: home", () => {
    for (const rest of [1130, 1200, 1250]) {
      expect(simulate(box, [{ x: 100, y: 40 }], 400, { x: rest, y: 40 }), `rest ${rest}`).toMatchObject({ offset: 0, side: 0 });
    }
  });
  it("resting on the home spot: the orb is home and stays (no bounce)", () => {
    const st = simulate(box, [{ x: 100, y: 40 }], 400, { x: 900, y: 40 });
    expect(st.side).toBe(0);
  });
});

describe("any rest position: home within 0.3 s and no bounce afterwards", () => {
  it("random paths, random rest spots (including on the home spot and on the displaced orb)", () => {
    const box: DodgeBox = { left: 810, width: 301, height: 105, screenW: 1920, screenH: 1080, pos: "top" };
    const bad: string[] = [];
    for (let k = 0; k < 4000; k++) {
      let st: DodgeState = DODGE_START;
      let now = 0;
      let cur = { x: rnd() * 1920, y: rnd() * 250 };
      const feed = (c: { x: number; y: number }) => { st = stepDodge(st, box, c, now); now += TICK; cur = c; };
      for (let w = 0; w < 1 + Math.floor(rnd() * 5); w++) {
        const to = { x: rnd() * 1920, y: rnd() * 250 };
        const n = 2 + Math.floor(rnd() * 25);
        for (let i = 1; i <= n; i++) feed({ x: cur.x + ((to.x - cur.x) * i) / n, y: cur.y + ((to.y - cur.y) * i) / n });
      }
      const rest = { ...cur };
      for (let i = 0; i < 4; i++) feed(rest); // 0.28 s of rest
      let changes = 0;
      let prevSide = st.side;
      const homeAfter = st.side === 0;
      for (let i = 0; i < 40; i++) { feed(rest); if (st.side !== prevSide) changes++; prevSide = st.side; }
      if (!homeAfter && st.side !== 0) bad.push(`not home ${JSON.stringify(rest)}`);
      if (changes > 1) bad.push(`bounce ${JSON.stringify(rest)}`);
    }
    expect(bad.slice(0, 3), `${bad.length} bad`).toEqual([]);
  });
});
