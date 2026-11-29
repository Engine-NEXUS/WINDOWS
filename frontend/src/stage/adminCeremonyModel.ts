// Pure model for the Administrator check panel (no DOM): which state the panel is in and how it ends.
export type CeremonyPhase = "scanning" | "pass" | "fail";
export type PanelState = "hidden" | "scanning" | "pass" | "fail";

export const TICKS = 60;
/** How long a finished panel stays before it folds away, ms. A failure leaves quickly and looks the same for every cause. */
export const HOLD_MS: Record<"pass" | "fail", number> = { pass: 1800, fail: 900 };

export function nextState(_current: PanelState, phase: string): PanelState {
  return phase === "scanning" || phase === "pass" || phase === "fail" ? phase : "hidden";
}

export function tickPositions(): Array<{ x1: number; y1: number; x2: number; y2: number }> {
  return Array.from({ length: TICKS }, (_, i) => {
    const a = (i / TICKS) * 2 * Math.PI - Math.PI / 2;
    return { x1: 115 + 82 * Math.cos(a), y1: 115 + 82 * Math.sin(a), x2: 115 + 96 * Math.cos(a), y2: 115 + 96 * Math.sin(a) };
  });
}

/** Panel top-left in CSS px, centred under the orb capsule. */
export function panelPlacement(rect: { x: number; y: number; w: number; h: number }, dpr: number, size = 230, gap = 16) {
  const d = dpr || 1;
  return { left: (rect.x + rect.w / 2) / d - size / 2, top: (rect.y + rect.h) / d + gap };
}
