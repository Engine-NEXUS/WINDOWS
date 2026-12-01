/**
 * Orb dodge: the wake orb steps sideways out of the way when the mouse comes near it, and comes back
 * when the mouse has been gone for a moment. Pure (clock and cursor are inputs) so it is tested without a screen.
 *
 * Rules:
 *  - The orb's "home" box is where it normally sits (top or bottom centre).
 *  - When the cursor gets within NEAR_PX of the orb's current box, the orb slides away from the cursor
 *    (cursor left of the orb's centre -> the orb goes right, and the other way round). The side is fixed
 *    for the whole dodge, so the orb never flips under the cursor.
 *  - While the cursor keeps pushing, the orb keeps clearing it by CLEAR_PX, never moving back toward it.
 *  - Only a moving cursor pushes it. As soon as the pushing stops it returns home after RETURN_DELAY_MS, wherever the
 *    cursor rests; a resting cursor never makes it dodge again, so there is no bounce.
 *  - It never leaves the screen (EDGE_PX gap).
 */

export interface DodgeBox {
  /** Home left edge, CSS px. */
  left: number;
  width: number;
  height: number;
  screenW: number;
  screenH: number;
  pos: "top" | "bottom";
}

export interface DodgeState {
  /** Horizontal shift from home, CSS px (0 = home). */
  offset: number;
  /** +1 = dodged to the right, -1 = to the left, 0 = at home. */
  side: -1 | 0 | 1;
  /** When the cursor first left the home zone while dodged (ms), or null. */
  awaySince: number | null;
  /** Cursor position on the previous tick, to tell a moving cursor from a resting one. */
  last: { x: number; y: number } | null;
}

export const DODGE_START: DodgeState = { offset: 0, side: 0, awaySince: null, last: null };

export const NEAR_PX = 10;
export const CLEAR_PX = 12;
// Larger than NEAR_PX on purpose: the orb must not return into the trigger zone and bounce.
export const RETURN_MARGIN_PX = 16;
export const RETURN_DELAY_MS = 120;
// A cursor must travel at least this far between two ticks to count as pushing the orb.
export const MOVE_PX = 3;
export const EDGE_PX = 8;
// The orb only ever steps this far from home, however far the cursor keeps going.
// Past this range the cursor simply crosses the orb (the stage is click-through, nothing is blocked)
// and the orb is still close enough to come straight back instead of running to a screen corner.
export const MAX_DODGE_PX = 150;

function inZone(box: DodgeBox, left: number, margin: number, x: number, y: number): boolean {
  if (x < left - margin || x > left + box.width + margin) return false;
  return box.pos === "top" ? y <= box.height + margin : y >= box.screenH - box.height - margin;
}

export function dodgeBounds(box: DodgeBox): { min: number; max: number } {
  return {
    min: Math.max(EDGE_PX - box.left, -MAX_DODGE_PX),
    max: Math.min(box.screenW - EDGE_PX - box.left - box.width, MAX_DODGE_PX),
  };
}

export function stepDodge(
  st: DodgeState,
  box: DodgeBox,
  cursor: { x: number; y: number } | null,
  now: number,
): DodgeState {
  const { min, max } = dodgeBounds(box);
  const clamp = (v: number) => Math.max(min, Math.min(max, v));
  const curLeft = box.left + st.offset;
  const last = cursor;

  // Cursor unknown (other monitor, off Windows): treat as far away.
  const nearCurrent = cursor ? inZone(box, curLeft, NEAR_PX, cursor.x, cursor.y) : false;
  // Only a cursor that is actually moving pushes the orb. A cursor that rests on it (e.g. after the orb came home
  // under it) does nothing, so the orb never bounces and always goes home as soon as the pushing stops.
  const moving = cursor ? (st.last ? Math.hypot(cursor.x - st.last.x, cursor.y - st.last.y) >= MOVE_PX : true) : false;

  if (cursor && nearCurrent && moving) {
    let side = st.side;
    if (side === 0) side = cursor.x < curLeft + box.width / 2 ? 1 : -1;
    let offset = st.offset;
    if (side === 1) {
      // Clear the cursor on its right-hand side; only ever move further right.
      offset = Math.max(offset, cursor.x + CLEAR_PX - box.left);
    } else {
      offset = Math.min(offset, cursor.x - CLEAR_PX - (box.left + box.width));
    }
    return { offset: clamp(offset), side, awaySince: null, last };
  }

  if (st.side === 0) return { ...st, last };

  // Dodged and not being pushed: go home after a short moment.
  const since = st.awaySince ?? now;
  if (now - since >= RETURN_DELAY_MS) return { ...DODGE_START, last };
  return { ...st, awaySince: since, last };
}
