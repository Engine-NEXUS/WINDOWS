# 204 — Quiet agent notices and "keep the laptop awake until Claude finishes" (2026-11-27)

Plan: `docs/features/203-agent-finish-informing-and-sleep-awake-plan.md` (phases N0 and N1). Owner dropped the screen-off wake, sleep messages and listening mode; those are not built.

## What changed
**Quiet notices (N0).** New setting `agentNotices` (`quiet` default, `all`; Command Hub > Agent Island > "When an agent finishes"). In `quiet` an agent finishing or needing input shows NO card on the right: `agent_attention.rs` and `agent_lifecycle_runtime.rs` publish the toast only when `cards_enabled` (pure `cards_wanted`: only the exact value `all`). The agent island pill and its Allow / Deny card are untouched. The spoken line stays: "Claude Code has finished, sir.", only when you are not looking at that agent (unchanged rule), turns of 45 s or more, 3-minute cooldown.

**Keep the laptop awake until an agent finishes (N1).** New voice rule in `parse_coding_command` (`intent_parser.rs`): "keep the laptop/pc/computer awake until|till|while <agent> finishes|is done|stops|works", "stay awake while ...", "keep it awake until it finishes", with an optional "and tell me". Handled by `run_watch_agent_task` (`orchestrator.rs`), which now:
* watches the agent you are already running through its hook (`start_desktop_or_ide_watch`: pinned keep-awake lease + the real Stop hook; filesystem silence never counts), using that agent's own last folder;
* says what it will do: "Understood, sir. I'll keep the laptop awake and tell you when Claude Code finishes." If the agent has no hook yet it says "say hook up claude first" and promises nothing; unknown agents get the list it can follow;
* with no agent named ("until it finishes") finds it from the window in front or the process under it;
* says the finish line itself ("Claude Code has finished, sir." / "stopped with an error, sir."), even when the agent is in front of you. The background announcer stays quiet for that agent while the watch runs and for 45 s after (`is_voice_watched`, `finish_is_spoken(watching, voice_watch_active)`) so nothing is said twice.

**Bug fixed on the way.** The old "watch claude" voice path started a NEW Claude CLI session in a PTY (`agent_watch::start_watch` with no prompt) instead of watching yours. It no longer does; starting an agent stays with "ask claude to ...".

**Test fix.** `agent_island::a_hidden_island_is_forced_off_screen_and_repaired` searched for `SW_HIDE;` but the source has `SW_HIDE)`; it never could pass. Search string corrected (the island code was right).

## Verified
Rust (separate target dir, `cargo test --lib --features custom-protocol`): 798 related tests pass (intent_parser, watch_power, agent_*, commands, orchestrator, power_plan, notify); new tests: `cards_only_in_all_mode`, the dedupe case in `plain_and_while_away_wordings`, `watch_replies_only_promise_what_will_happen`, `a_finished_voice_watch_keeps_the_background_line_quiet_for_a_while_then_stops`, `the_finish_line_names_the_agent_and_the_outcome`, `keep_awake_until_an_agent_finishes_watches_that_agent` (phrasings, "it/this", and near-misses that must not start a watch). Mutation check: making the gate always on and ignoring the voice watch both fail tests.
## Not verified
Nothing run live. Open: a real Claude turn with the watch (does the Stop hook complete it and is the line spoken once?), the watch when two sessions of the same agent finish, the watch when the agent is not running yet (it waits for the next finish), "all" mode still showing the card. The right-side card for non-agent alerts (mail, GitHub) is unchanged.
