# 203 — Orb dodge gets a range; Ghostwriter no longer opens a page (2026-11-27)

## 1. Orb ran to the screen corner
Owner: moving the mouse near the orb, it did not go home and followed the cursor to the corner.
Cause: `stepDodge` kept the offset ahead of a pushing cursor with no limit except the screen edge, so a cursor sliding along the top bar pushed the orb all the way across.
Fix (`frontend/src/stage/orbDodge.ts`): `MAX_DODGE_PX = 150`, applied in `dodgeBounds`. The orb steps at most 150 px from home. Past that the cursor crosses the orb (the stage is click-through, nothing is blocked) and, once it leaves the home and dodged zones for 350 ms, the orb returns.
Tests: two "overlap allowed" assertions now stop at the range; new tests "cursor to the corner never drags the orb past its range" (both directions) and "after the cursor runs on to the corner, the orb returns home". 26 dodge tests pass.

## 2. Ghostwriter opened a page
"type for me" (and "ghostwriter", "take a letter", ...) enters the Ghostwriter room, and every turn called `show_ghostwriter_card`, which opened the response sidebar window.
Fix (`src-tauri/src/orchestrator.rs`): the card is only refreshed if the sidebar is already open; Ghostwriter never opens it. With no card, a dictated line gets a short "Noted, sir."; entering and replies are still spoken. Exit hides the sidebar only if it exists.
Not changed: what "type for me" means. It still drafts for a WhatsApp contact and sends on "send it". Typing straight into the focused window is the separate dictation mode ("start typing"). If you want "type for me" to be that, say so.

## Verified / not
cargo check clean; frontend tsc clean. Not run live (needs a rebuild). Not verified: 125/150% scaling, the Ghostwriter flow by voice.

## 3. The "Opened Notepad" card follows the orb (same day)
Owner: the card should move with the orb like the agent bar does (pushed down when the orb opens, taken back when it closes), not stay behind.
The card is the stage's action receipt (`ActionReceipt.tsx`). It used a fixed slot and a 6 s timer, independent of the orb.
Fix: `frontend/src/stage/orbFollow.ts` (new; pure `placeReceipt` plus a tiny store). `OrbFrame` publishes whether the orb is shown, docked at the top, how far its capsule reaches and its dodge step. A receipt that arrives while the orb is on screen hangs under the capsule (never above its normal slot), steps sideways with the orb's dodge, and when the orb closes it goes up and away with it and fades (same slide curve as the orb). A receipt that arrives with no orb on screen behaves as before. `ghost.css`: transform transition 520 ms.
Tests: `orbFollow.test.ts` (7). Frontend 1,333 pass, tsc and IPC gate clean. Not rebuilt or seen live; a receipt that lands a moment before the orb counts as shown is not tied to it (old behaviour).

## 4. Orb did not come home after a push (same day, confirmed live by the owner)
Owner: pushed to one side and moving on, the orb stayed displaced, and the return was slow.
Cause: the return waited for the cursor to be clear of the home spot and of the displaced orb, and a resting cursor kept it out.
Fix (`orbDodge.ts`): only a moving cursor (>= 3 px per 70 ms tick) pushes the orb; once the pushing stops it returns after `RETURN_DELAY_MS` = 120 ms wherever the cursor rests. A resting cursor never makes it dodge again, so it does not bounce. `DodgeState` gained `last` (previous cursor position).
Tests: 4,000-path fuzz (any rest spot ends home within 0.3 s, at most one side change afterwards), the reported cases from both sides, old "resting keeps it out" tests rewritten. Frontend 1,339 pass, tsc clean. Owner confirmed it works on the running build.
Side effect: waking the orb under a resting cursor makes it step aside once, then come home.

## 5. Receipt card: no sliding in, moves to the top spot when the orb closes (same day)
Owner: the "Opened Notepad" card appeared sliding in from a side, and when the orb closed it left with the orb instead of moving up to the top spot where the orb was (like the agent bar).
Causes (both from section 3): the new `transform` transition made a fresh card glide in from the top-left corner; and `placeReceipt` parked a card above the screen when the orb closed.
Fix: `ActionReceipt.tsx` places a new card without animating `transform` (it only fades in, `placeWithoutSliding`); `orbFollow.ts` sends the card to `TOP_REST` (6 px, the agent bar's rest line) when the orb closes, and it stays until its own 6 s timer ends instead of being hidden. Tests updated. Not seen live yet.
Known limit: with agents running the island also rests at that top spot, so a card parked there can overlap the island pill.
Click-through check (live, owner woke the orb and ran "open notepad"): a probe of 310 points over the orb and card area, 68 samples, **0 points owned by NEXUS windows** while the orb and card were on screen.
