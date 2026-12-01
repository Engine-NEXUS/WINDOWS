# 201 — Orb dodge: implementation record (2026-11-26)

Plan and research: [features/201](../features/201-orb-dodge-research-and-plan.md).
Branch when built: `feat/sidebar-system` (working tree, **not committed**). This is separate from PR 80.

## 1. Files changed

| File | Change |
|---|---|
| `frontend/src/stage/orbDodge.ts` (new) | The pure rules: `stepDodge`, `dodgeBounds`, `DODGE_START`, constants. No DOM, no clock, no Tauri. |
| `frontend/src/stage/orbDodge.test.ts` (new) | 10 unit tests of single steps. |
| `frontend/src/stage/orbDodge.sim.test.ts` (new) | 14 continuous simulations on the same 70 ms tick the page uses. |
| `frontend/src/stage/OrbFrame.tsx` | `dodgeRef`, the store flag, the offset in `applyRect` (pebble and classic), and the poll effect (about lines 696 to 809). |
| `frontend/src/store/assistant.ts` | `orbDodge` flag and `setOrbDodge` (localStorage key `nexus:orb_dodge`, default on). |
| `frontend/src/stage/orbRuntime.ts` | Reads `orbDodge` from `get_settings` at boot; applies it from `settings:updated`. |
| `frontend/src/settings-sidebar/SettingsSidebarApp.tsx` | `orbDodge` in the `Settings` type and defaults; "Orb and the mouse" section with the switch "Step aside for the mouse" at the top of the Display page. |
| `src-tauri/src/commands.rs` | `NexusSettings.orb_dodge` (serde default true) and `orb_dodge: true` in `Default`. |
| `src-tauri/src/stage.rs` | `stage_cursor_pos()` command, returns `Option<(i32, i32)>` from the existing `cursor_pos()`. |
| `src-tauri/src/lib.rs` | `stage::stage_cursor_pos` added to `generate_handler!`. |

Related, same session, not part of the dodge: `src-tauri/dev_tools/ocr_probe.rs`, `src-tauri/dev_tools/loopback_probe.rs` and their `[[example]]` entries in `src-tauri/Cargo.toml`; plan [features/200](../features/200-screen-translate-while-scrolling-plan.md).

## 2. How it works in the code

1. `OrbFrame` keeps the current offset in a ref (`dodgeRef`), not in React state. A state change would re-render the whole orb every 70 ms. A ref plus a direct style write is cheap and also avoids the stage CSP (it drops inline `style` props).
2. `applyRect` already positions the orb. For the pebble capsule it now writes `translate3d(<offset>px, 0, 0)` and a transition of `opacity 0.3s, transform 0.26s cubic-bezier(0.22, 1, 0.36, 1)`. For the classic capsule it adds the offset to the x term of its existing `translate3d`.
3. A `useEffect` starts a 70 ms interval only when all of these are true: the setting is on, the orb is shown, a rect exists, the user is not calibrating, and the page is running inside Tauri. Otherwise it stops and resets the offset to 0.
4. Each tick calls `invoke("stage_cursor_pos")`. A busy flag stops overlapping calls if one takes longer than a tick. The result is physical pixels, divided by `devicePixelRatio` to get CSS pixels.
5. The home box is built per capsule style (pebble: left `(innerWidth - 301) / 2`, width 301, height 105; classic: from the Rust rect).
6. `stepDodge` returns the next state. If the offset changed, the effect stores it and calls `applyRect` again, which starts the 0.26 s slide.
7. Nothing is stored and no hitbox is registered.

## 3. Constants (final)

```
NEAR_PX = 10          // trigger distance from the orb's current box
CLEAR_PX = 12         // how far the orb stays ahead of a pushing cursor
RETURN_MARGIN_PX = 16 // widened zone the cursor must leave before coming home (> NEAR_PX on purpose)
RETURN_DELAY_MS = 350 // how long the cursor must be gone
EDGE_PX = 8           // gap kept to the screen edge
poll = 70 ms          // in OrbFrame.tsx
slide = 0.26 s        // CSS transition
```

## 4. Verification

All of this was run on this laptop.

| Check | Result |
|---|---|
| Unit tests (`orbDodge.test.ts`) | 10 passing |
| Continuous simulations (`orbDodge.sim.test.ts`) | 14 passing: approach from both sides at 150, 600, 2000 and 6000 px/s never ends under the cursor; offset stays on screen on every tick; no jitter (offset only moves one way while the cursor is near); a pointer passing below the bar does not move the orb; 10 dodge-and-return cycles; a parked cursor never causes a bounce over 30 s and never lets the orb back for 60 s; small screens; a push-then-pull-back never drags the orb toward the cursor; a far shove then a rest over the old spot keeps it out; a small step ends within 20 px of the cursor; returns after dropping below the bar; returns after a short sideways move |
| Full frontend suite | 1,321 passing at the last run, no failures |
| `tsc --noEmit` | clean |
| IPC contract gate | passes with the new command |
| `cargo check` (Rust) | clean |
| Release build | built twice with `node nexus.mjs build` (contributor profile); the final build was copied to `C:\NEXUS-Dev` (`nexus.exe`, 113,345,536 bytes, 26 Nov 2026 7:29:20 PM) |
| Launch | started from `C:\NEXUS-Dev` as PID 28976 on 2026-11-26; log shows `[BOOT] stage ready after 1s` and no panic |

### Mutation checks (do the tests catch broken rules?)

Five deliberate breakages of `orbDodge.ts` were tried against the first constants:

| Mutant | First run | After adding tests |
|---|---|---|
| Side chosen again on every tick (orb flips) | caught | caught |
| Offset allowed to move back toward the cursor | **survived** | caught (push-then-pull-back test) |
| Return allowed under a cursor still on the home spot | **survived** | caught (parked-cursor and far-shove tests) |
| Edge clamp removed | caught | caught |
| Return delay removed | caught | caught |

After the constants were tightened, one more mutant (`RETURN_MARGIN_PX` raised to 40) survives. It only changes how far the cursor must travel before the orb returns, and no test pins that distance. This was accepted; the three bounce tests guard the part that matters.

## 5. Problems met and how they were fixed

1. Two mutants survived at first (table above). Fixed by adding three tests for the exact failure each one represents.
2. After the first live test the owner said the gap was too big and the orb did not come back. Cause: 56 px trigger, 44 px clearance, a 40 px return zone that covered the tab strip, and a 700 ms delay. Fixed with the constants in section 3 and new tests for "small step" and "returns after dropping below the bar".
3. Tightening the constants broke several existing assertions (hard-coded x positions 790 and 1130, a pull-back test, and a threshold of 780). Fixed by moving the positions to 802 and 1118, using `CLEAR_PX` in the assertions instead of a number, and raising the threshold to 805.
4. One launch command returned an internal tool error, so its result was lost. A later check found no NEXUS process. The app was relaunched on request and confirmed running.

## 6. How to test it yourself

1. Run NEXUS (from `C:\NEXUS-Dev`, contributor profile).
2. Say "Nexus" so the orb appears at the top.
3. Move the mouse along the top of the screen toward the orb. The orb should slide aside just before the pointer arrives, with a small gap.
4. Move the mouse down into the page. The orb should slide back in about half a second.
5. Open Command Hub, Display, switch "Step aside for the mouse" off and repeat. The orb should stay still.
6. Click Brave's address bar while the orb is showing. It must work.

What to report if it feels wrong: "gap too big", "gap too small", "comes back too slowly", "comes back too fast and bounces". Each maps to one constant in section 3.

## 7. Not verified

- The feel with the final constants on the owner's live run.
- 125 and 150 percent display scaling, and a second monitor.
- The classic capsule style and the Hub switch in the running app.
- No commit has been made. The work is in the working tree next to the files listed in section 1.

## 8. Cleanup

`A:\NEXUS\NEXUS\build-dodge.log` is a leftover build log in the repo root and can be deleted. `.claude/` and `.codex-tasks/` were left alone on purpose.
