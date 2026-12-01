/**
 * What the wake orb is doing right now, shared with the stage cards that hang under it (the action receipt).
 * OrbFrame publishes; a card reads. Pure helpers plus a tiny store, no React, so the rules are tested without a screen.
 */

export interface OrbFollow {
  /** The orb is on screen. */
  shown: boolean;
  /** The orb is docked at the top of the screen. */
  top: boolean;
  /** How far down its capsule reaches, CSS px (0 when hidden or at the bottom). */
  reach: number;
  /** Its sideways step away from the mouse, CSS px. */
  dodge: number;
}

let state: OrbFollow = { shown: false, top: true, reach: 0, dodge: 0 };
const listeners = new Set<() => void>();

export function getOrbFollow(): OrbFollow {
  return state;
}

export function setOrbFollow(patch: Partial<OrbFollow>): void {
  const next = { ...state, ...patch };
  if (next.shown === state.shown && next.top === state.top && next.reach === state.reach && next.dodge === state.dodge) return;
  state = next;
  listeners.forEach((fn) => fn());
}

export function subscribeOrbFollow(fn: () => void): () => void {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

export const RECEIPT_GAP = 8;
/** Where the orb sat and where the agent bar rests: the card goes here when the orb closes (px from the top edge). */
export const TOP_REST = 6;

export interface ReceiptPlacement {
  /** Top edge of the card, CSS px (negative = parked above the screen). */
  y: number;
  /** Sideways shift, CSS px (follows the orb's step). */
  dx: number;
  /** The orb it hung under has gone and the card has moved up to the orb's old spot (it stays until its own timer ends). */
  leave: boolean;
}

/**
 * Where the receipt goes. `attached` = the orb was on screen when the receipt arrived: then the card hangs under the orb
 * (never higher than its normal slot, never touching the capsule), steps sideways with it, and when the orb closes the
 * card glides up to the top spot where the orb was (like the agent bar) and stays there until its own timer ends. A receipt that arrived with no orb on screen keeps its slot.
 */
export function placeReceipt(o: OrbFollow, attached: boolean, slotY: number, _cardH: number): ReceiptPlacement {
  if (!attached) return { y: slotY, dx: 0, leave: false };
  if (!o.shown) return { y: TOP_REST, dx: 0, leave: true };
  if (!o.top) return { y: slotY, dx: 0, leave: false };
  return { y: Math.max(slotY, o.reach + RECEIPT_GAP), dx: o.dodge, leave: false };
}
