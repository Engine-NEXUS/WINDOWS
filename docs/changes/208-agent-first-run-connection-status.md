# 208 - Agents: first-run connection check and a status list in the Command Hub

## Why
Installing NEXUS already connects the coding agents it finds (`agent_autohook.rs`, 25 s after start, then every 30 min, setting `agentAutoHook`, default on). What was missing was a way to see whether it worked: a hook can be written and still never fire.

## Built
- `agent_link.rs` (pure): per agent found on the laptop, one of Reporting / Connected-waiting-for-first-event / Not connected / Watched only (Trae has no hook mechanism). A hook that has not fired is never shown as working. `first_run_summary` builds the one spoken line after the first connect ("Claude Code is reporting; Antigravity is connected, restart it once; ...").
- `agent_autohook.rs`: `status_rows()`, IPC `agent_connect_status` and `agent_connect_now` (a scan the user asked for, which runs even when the automatic scan is off); the first-scan announcement now uses the summary.
- Command Hub > Agent Island: "Agents found on this laptop" list (refreshes every 5 s) and a "Connect now" button.

## Verify
- 7 new unit tests in the agent-watch harness (`scripts/agent-watch-harness`); existing harness tests still pass.
- `tsc` shows no error in the changed file (two existing errors about a missing `@mediapipe/tasks-vision` package in this container).
- The Tauri crate was NOT compiled here (Windows-only dependencies); the Rust edits to `agent_autohook.rs` and `lib.rs` need `cargo check` on the laptop.
- Not run live: Claude Code, Antigravity and OpenCode on a real Windows install.

## Per-icon hover on the Agent Island
Each logo on the island now describes its own agent when hovered (state, current tool, folder, elapsed time, waiting permission requests; one line per session), and the expanded island opens on the agent whose icon the cursor was on last, so each icon leads to its own status and its own Approvals. Pure helpers `chipSummary` and `sessionKeyFor` in `agentIslandModel.ts` (2 new tests; 58 agent-island tests pass). Checked in the dev preview with two agents: hovering Claude Code opens on Claude Code, hovering Antigravity opens on Antigravity. Not checked on the real island (its hover comes from Rust over a click-through window).
