# 202 — Agent Island: invisible wall after the island hides (2026-11-26)

Owner report: after the agent tracker stopped, the bar was gone but an invisible area at the top centre still could not be clicked or hovered.

## Cause (measured live on the running build, PID 28976)
The island window is shown with raw Win32 calls (`notify_toast::show_without_focus`), so tao's cached "visible" flag never learns the window is on screen. When the island went to `Hidden`, `agent_island.rs` called `w.hide()` only, which can be a no-op. Polling the window each 2 s: at 20:38:40 the log said `Hidden` while `IsWindowVisible` stayed True. In `Hidden` the tick also stopped maintaining click-through, so if the cursor was over the island when it hid (`Expanded -> Hidden, cursor inside = true`, seen in the log) the window kept its non-click-through style: an invisible 570 x 323 wall at the top centre. It only went away when the 120 s destroy timer fired.

## Fix (`src-tauri/src/agent_island.rs`)
- `force_hide`: click-through first, then tao `hide()`, then raw `ShowWindow(SW_HIDE)`. Used for the Hidden transition.
- Every tick while Hidden: if `IsWindowVisible` says the window is still on screen, log a warning and force it off again.
- Test `a_hidden_island_is_forced_off_screen_and_repaired` (source guard: no bare `w.hide()`, order of the three steps).

## Verified / not verified
- Verified: the cause on the live app (mode Hidden, window visible); `cargo check --lib` clean after the change.
- NOT verified: the fix in a running build (needs a rebuild and relaunch), the new unit test (full `cargo test` fails on `ort-sys` here), multi-monitor.
