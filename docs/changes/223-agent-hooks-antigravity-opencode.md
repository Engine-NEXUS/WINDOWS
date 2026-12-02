# 223 — Antigravity and OpenCode report to the Agent Island again (2026-12-01)

## Causes
| Agent | Cause |
|---|---|
| Antigravity | Its hooks named a script that was not at that path (its log: "The system cannot find the path specified"). The only copy sat in the private storage of a packaged desktop app, written there when NEXUS was once started from inside that app. NEXUS never rewrote it: a settings file naming the script counted as connected |
| OpenCode 2.4.2 | It refused the plugin: "must export a default definition with an id and an effect or setup function" |

## Changed
* The hook script is written at start and at every scan when missing or out of date (`ensure_script`).
* An older NEXUS hook is replaced (`is_outdated`: OpenCode and Kilo plugin text, Antigravity without a tool event).
* OpenCode plugin: default export with `setup` (OpenCode 2: turn start and end, tool calls, permission prompts, last reply) and `server` (OpenCode 1). Only a tool's command, file, address or search is sent. The format was read from the installed program.
* Antigravity: `PostToolUse` added, from its own hooks document. **`PreToolUse` is deliberately not used**: Antigravity makes that hook decide, so it would change permission prompts. The island therefore shows the last finished tool. Its repeated "start" no longer clears the list, and its `conversationId` separates conversations.
* Hook scripts give up connecting after 1 s, so a closed NEXUS does not slow an agent.

## Checks
* Rust library tests, `owner-laptop` build: 3831 passed, 0 failed, 49 ignored. Plugin contract tests: 7 passed. Repository, IPC, turn-end and dead-code checks passed.
* Each new rule broken once: 11 of 11 Rust and 5 of 5 plugin breaks caught.
* Build `a85d6c7c85cb1ecd`, run from the test folder.

## Seen live
* The script was written at start; Antigravity start and stop events arrived and no new hook errors appeared.
* A private OpenCode server loaded the new plugin with no load error.
* The owner tried it and reported it working without issues. The log shows 17 Antigravity start and 5 stop events after the restart and no errors.

## Not verified
* OpenCode events from a real session: none reached NEXUS up to this check.
* OpenCode 1, Kilo.
