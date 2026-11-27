# 201 — Orb dodge: the wake orb steps out of the way of the mouse (research and plan)

Status: BUILT and test-verified (2026-11-26); live feel tuned once with the owner, not yet re-confirmed after the final tuning. Implementation record: [changes/201](../changes/201-orb-dodge-implementation.md).
Related: overlay click-blocking fix (AGENTS.md, 2026-11-22), pebble capsule (feature 106), stage shell (feature 63), screen-translate plan (200).

## 1. What the owner asked

> "I don't want the wake-up orb to interrupt my laptop control and experience. If I move the mouse near the orb it moves to the left or right accordingly when I go near it, so I can set it."

In plain terms: the orb sits at the top (or bottom) centre of the screen. That is exactly where Brave's tab strip and address bar are. The owner wants:

1. When the mouse comes near the orb, the orb slides sideways, away from the mouse.
2. When the mouse leaves, the orb goes back to where it was.
3. A setting to turn this on or off ("so I can set it").

Live feedback after the first build (verbatim): "the gap is too big when I move the mouse near the orb, after it doesn't go back to its initial position, just move a little, a bit closer to the mouse, not too much difference." That produced the tuning in section 6.

## 2. Research: what is true about the stage window

These facts decide the whole design. They come from the code and from earlier incidents, not from guesses.

| Fact | Where it comes from | Consequence |
|---|---|---|
| The orb is not its own window. It is a positioned `<div>` inside the one fullscreen, transparent, click-through `stage` window. | AGENTS.md "Wakeup Orb Redesign - Single-Stage Shell Migration" | The orb can be moved with CSS only. No native window moves. |
| The stage ignores the mouse (`set_ignore_cursor_events`), except inside registered hitboxes. | `stage.rs` hitbox loop | The page never receives `mousemove`. A DOM listener would see nothing. The cursor must come from Rust. |
| Windows exposes the cursor with `GetCursorPos`. `stage.rs` already calls it (`cursor_pos()`) for the hitbox loop. | `stage.rs` | One tiny Tauri command can return it. No new native API. |
| The stage CSP drops inline `style` props from React. | AGENTS.md stage notes | Position must be set by writing `el.style` directly (the existing `applyRect` already does this). |
| The pebble capsule is 301 x 105 CSS px, docked top or bottom centre. The classic capsule gets its rect from Rust. | `OrbFrame.tsx`, `window_manager.rs` | The "home box" is known on the page side. |
| The 2026-11-22 click-blocking bug was caused by an orb rect that swallowed clicks. | AGENTS.md "Overlay click blocking fixed" | The orb must NOT become an interactive hitbox because of this feature. Dodging works by moving away, not by capturing the mouse. |
| Orb visibility is decided in one place (`useGhostOrbShown`, `isShown`). | `OrbFrame.tsx` | Polling is tied to that flag, so nothing runs while the orb is hidden. |

Alternatives considered and rejected:

| Option | Why not |
|---|---|
| Listen to `mousemove` on the page | Does not work. The stage is click-through, so the page gets no mouse events. |
| Make the whole stage receive the mouse | Would block every click on the desktop. This is the exact bug fixed on 2026-11-22. |
| Global low-level mouse hook in Rust | Heavier, needs a hook thread, and can slow the system or trip antivirus. Polling `GetCursorPos` at ~14 Hz is enough for a 105 px-tall target. |
| Move the native window | The orb no longer has its own window. |
| Fade the orb out near the mouse | The owner asked for it to move left or right, and fading would still hide the orb exactly when the user is looking there. |
| Event push from Rust to the page at 60 Hz | More moving parts than a poll and no visible gain. |

## 3. Design

### 3.1 Data flow

```
Rust: stage_cursor_pos()  --->  page poll (every 70 ms, only while shown)
   GetCursorPos (physical px)        |
                                     v
                      divide by devicePixelRatio  -> CSS px
                                     |
                                     v
                  stepDodge(state, box, cursor, now)   (pure, in orbDodge.ts)
                                     |
                         new horizontal offset (px)
                                     |
                                     v
              applyRect(): translate3d(offset, y, 0)   (CSS transition 0.26 s)
```

### 3.2 The rules (pure state machine, `orbDodge.ts`)

State: `{ offset, side, awaySince }`. Inputs: the home box, the cursor (or unknown), the clock.

1. The orb is "near" when the cursor is within `NEAR_PX` of the orb's **current** box. For a top orb that means `y <= height + margin`. For a bottom orb, `y >= screenH - height - margin`. The horizontal test is the box width plus the margin on each side.
2. On the first contact the side is chosen once: cursor left of the orb's centre means the orb goes right, otherwise left. The side stays fixed for the whole dodge, so the orb never flips under the cursor.
3. While the cursor keeps pushing, the offset only ever grows away from it, keeping `CLEAR_PX` ahead of the cursor. It never moves back toward the cursor.
4. The offset is clamped so the orb keeps `EDGE_PX` (8 px) of the screen edge.
5. Coming home: the orb returns only after the cursor has been away from **both** the home zone and the dodged zone (each widened by `RETURN_MARGIN_PX`) for `RETURN_DELAY_MS`. The two zones are checked because a cursor resting on the old home spot would otherwise make the orb return under it, then dodge again, then return: a bounce.
6. `RETURN_MARGIN_PX` is larger than `NEAR_PX` on purpose. This gap (hysteresis) is what stops the bounce at the boundary.
7. Unknown cursor (other monitor, not Windows, command failed) counts as far away. The orb stays or goes home. Nothing breaks.

### 3.3 Setting

`orbDodge`, default **on**, stored in `settings.json` (`NexusSettings.orb_dodge`, serde default true so old files keep working). A switch in Command Hub, Display page, section "Orb and the mouse", titled "Step aside for the mouse". The setting also lives in the frontend store (`nexus:orb_dodge` in localStorage) so the stage reacts instantly, and arrives by `settings:updated` and at boot from `get_settings`.

### 3.4 What the feature must never do

- Never register an extra hitbox. It must not add a place where clicks are swallowed.
- Never poll while the orb is hidden, while calibrating (drag/resize), or outside Tauri.
- Never write personal or cursor data anywhere. The cursor position is used in memory and discarded.
- Never fight calibration. While the owner drags the orb to place it, the offset is forced to 0.

## 4. Phases

| Phase | What | State |
|---|---|---|
| D0 | Research the stage facts (section 2) | done |
| D1 | Pure rules + unit tests | done |
| D2 | `stage_cursor_pos` command | done |
| D3 | OrbFrame polling + applying the offset (pebble and classic) | done |
| D4 | Setting (Rust field, store, boot read, live update, Hub switch) | done |
| D5 | Continuous simulation tests + mutation checks | done |
| D6 | Build, deploy to `C:\NEXUS-Dev`, live test by the owner | built twice; first live test led to tuning; second live test pending |
| D7 | Tuning from owner feedback (smaller gap, comes back) | done, see section 6 |

## 5. Acceptance checks

1. Move the mouse toward the orb along the top of the screen: the orb steps away before the cursor touches it.
2. The cursor is never on top of the orb (except when the orb is pinned at the screen edge by a cursor that went all the way there).
3. Move the mouse down off the bar: the orb returns home within about half a second.
4. Park the mouse where the orb used to be: the orb stays out and does not twitch.
5. Switch "Step aside for the mouse" off in Command Hub: the orb stays put.
6. A click on Brave's address bar still works while the orb is shown (no regression of the 2026-11-22 fix).

Checks 1 to 4 are covered by the continuous simulation tests. Checks 5 and 6 and the real feel need the owner on the live app.

## 6. Tuning history (so nobody retunes blind)

| Version | NEAR | CLEAR | RETURN_MARGIN | RETURN_DELAY | Owner reaction |
|---|---|---|---|---|---|
| First | 56 px | 44 px | 40 px | 700 ms | "Gap is too big" and "doesn't go back" |
| Now | 10 px | 12 px | 16 px | 350 ms | to be confirmed live |

Why the first version felt wrong:
- A 56 px trigger plus 44 px clearance made the orb leave early and sit far away.
- The 40 px return zone covered the whole browser tab strip, so a cursor resting anywhere along the top kept the orb away, and the 700 ms delay made it feel stuck.

Rule of thumb for retuning: keep `RETURN_MARGIN_PX > NEAR_PX`. If you make them equal or reverse them, the orb will bounce at the boundary. Three simulation tests exist to catch that.

## 7. Not verified

- The feel on the real laptop with the tightened constants (the owner's second live test).
- 125 percent and 150 percent display scaling. The code divides physical pixels by `devicePixelRatio`, but this was not run on a scaled display.
- A second monitor. The cursor command returns primary-desktop coordinates. On another monitor the orb simply stays home.
- Classic (non-pebble) capsule on a live run. It uses the same offset through `translate3d`, covered by the code path but not looked at live.
- The Hub switch in the running app (the control type-checks and the settings write was exercised only through unit and type checks).

## 8. Risks and honest limits

- Polling at 70 ms means a very fast flick can arrive at the orb between two polls. The simulations go up to 6,000 px/s and the orb still never ends under the cursor, because the offset is computed from the cursor's current position, not from its speed. The slide itself takes 0.26 s, so a fast flick may briefly touch the orb before it finishes moving. Nothing is clicked by this (the stage is click-through).
- The orb moves only horizontally. If the cursor sits at the very left or right edge, the orb is pinned by the screen edge gap and the cursor may end up over it. This is accepted and tested.
