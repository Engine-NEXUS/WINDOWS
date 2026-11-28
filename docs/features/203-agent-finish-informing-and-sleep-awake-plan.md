# 203 — Telling you when an agent finishes, keeping the laptop awake for it, and what sleep allows (plan, 2026-11-27)

PLAN ONLY. Nothing here is built. Sources: owner's two cases, the code read on 2026-11-27 (`agent_attention.rs`, `agent_lifecycle_runtime.rs`, `agent_monitor.rs`, `keep_awake.rs`, `notify_hub.rs`, `watch_power.rs`), this session's `nexus.log`, and two read-only research passes (below). Hardware facts were read on the owner's laptop; the rest comes from Microsoft documentation and is marked as such.

## 1. What the owner wants

**Case 1: the agent runs in the background.** The owner is in another app. The agent bar shows when an agent needs input. When it ends NEXUS says "Claude Code has finished, sir." / "Codex has finished, sir." This happens only when the owner is NOT looking at that agent's own app or CLI.

**Case 2: the agent is in front.** Nothing is announced by default. If the owner says "tell me when it's done" (or "keep the laptop awake until Claude finishes"), NEXUS keeps the laptop awake and says one line at the end, and also confirms by voice that it is watching.

**No notification clutter.** No right-side toast and no sidebar card for agent tasks. The spoken line and the agent bar are the only signals.

## 2. What exists today (verified in the log and code)

* A hook `Start` takes a screen hold, `Stop` releases it (14:43:52 taken, 14:44:42 released). So "keep awake while an agent works" already happens, silently and only for hooked agents.
* "Claude finished" reaches the owner through four overlapping paths:
  1. `agent_attention.rs` publishes a toast card (`notify_hub::publish_agent`, the top-right `notify-toast` window) and speaks `agent_done_*`. Only turns of at least 45 s with a 3-minute cooldown are told (`MIN_TASK_MS`, `TELL_COOLDOWN_MS`); it skips the spoken line when the owner is looking at that agent (`is_watched_agent`).
  2. `agent_lifecycle_runtime.rs` publishes a second receipt (`publish_agent_task`, `agent_task_*`) with its own toast and spoken line.
  3. An away log plus a welcome summary after 20+ minutes (`agent_monitor`).
  4. The Windows toast fallback (`notifyNative`).
* "keep the laptop awake" matches no voice phrase, so it went to the cloud and got a how-to (14:43:03).
* `watch_power.rs` already has a "track only" plan (no power action) for "track claude and tell me when they're done".

## 3. Sleep and wake: what is possible (research, read-only)

Laptop facts (read here): power state is **Modern Standby (S0 Low Power Idle), Network Connected**, plus Hibernate; **S3 is not available** (firmware and Device Guard). Plan "SAMSUNG MODE": display off 180 s, sleep 180 s, on mains and battery; wake timers allowed on mains only. Wake-capable devices: USB4 root router and the Wi-Fi adapter only. No microphone or audio device can wake the PC. The lid-close action could not be read. Feature 193's "S3 only" note was measured on another machine and is wrong for this one.

| Situation | Result |
|---|---|
| Screen off, system held awake (no display flag) | Agent keeps running at full speed. NEXUS keeps running. Works. |
| Modern Standby, first ~5 minutes on battery | NEXUS still ran and heard speech (log: standby entered 14:45:33Z, last line 14:50:32Z, resume 14:59:27Z). |
| Modern Standby, after the desktop apps are suspended | Agent and NEXUS are frozen. NEXUS cannot notice a finish or wake anything. |
| A power request while in Modern Standby | Delays the freeze: at most 5 minutes on battery, indefinitely on mains (documentation). Does not stop the user pressing sleep or closing the lid. |
| Wake timer | Wakes at a set time only, mains only here. Not "when the agent finishes". |
| Wake word from true sleep | Not possible: needs a driver-level keyword spotter with a Microsoft-registered keyword; none is exposed here. |
| Lid closed | Per-plan setting (Sleep or Do nothing); no program can override it. Unknown here. |

## 4. Design

### D1. Voice command for Case 2
* Phrases (new rule in the `watch_power.rs` "track" family, local, no cloud): "keep the laptop awake until claude finishes (and tell me)", "tell me when claude is done", "stay awake while codex works", "watch claude for me".
* A bare "keep the laptop awake" asks "Until when, sir?" and accepts "until claude finishes" or "for an hour".
* Confirmation, spoken once: "Keeping the laptop awake until Claude Code finishes, sir. I'll tell you when it's done." If that agent has no hook yet: say so and offer "hook up claude".
* Completion: one line, "Claude Code has finished, sir." (or "stopped with an error, sir." / "needs your input, sir."). Cancel with "cancel" / "never mind"; "what are you watching" answers from the existing plan store.
* A watch that was asked for by voice is announced even when the agent window is in front. Without a request, an agent that is in front is not announced.

### D2. Case 1 (default, background agents)
* Announced when the finished agent is not the foreground app or terminal. The existing `is_watched_agent` check decides this; keep it as the single rule.
* Keep the 45 s task floor and 3-minute cooldown so a short reply is not announced.
* Needs-input is shown on the agent bar and by the existing permission card; no toast.

### D3. One notification path, no toast
* New setting `agentNotices`: `quiet` (default: spoken line + agent bar only), `spoken`, `all` (today's behaviour).
* One gate at the shared point: `notify_hub::publish_agent` and `publish_agent_task`, plus the speak call in `agent_attention.rs`. In `quiet` nothing is published to the toast, the sidebar, the Windows toast or the away log for agent tasks. One spoken line per finish; the second path (`agent_task_*`) is made a no-op for speech when the first already spoke.
* The agent island pill and its Allow/Deny card are unchanged.
* Switch lives in Command Hub next to the Agent Island options.

### D4. Screen-off survival (the main change to keep-awake)
* While an agent works hold the SYSTEM awake but not the display: `ES_SYSTEM_REQUIRED` only, preferably as a named power request ("NEXUS: Claude Code running", visible in `powercfg /requests`). Drop `ES_DISPLAY_REQUIRED` from the agent lease so the screen can turn off after its timeout; keep the display flag only while NEXUS is speaking.
* On the `Stop` hook: ask for the display once (`ES_DISPLAY_REQUIRED`), check after about 1 s, and fall back to a 1 px input nudge if the panel is still dark; then speak.
* Whether the screen can safely go dark on this laptop depends on test T1 below; until it passes, keep the current behaviour (screen stays on) as the default and ship the system-only hold behind a setting.

### D5. Honest limits, spoken only when relevant
* On battery at watch start: "Keeping the laptop awake on battery, sir; it is at 57 percent." Optional floor: stop holding below a set percentage.
* If the lid action is Sleep: at watch start, "If you close the lid, the laptop will sleep and Claude Code will pause."
* After a real sleep (resume event): "The laptop slept for N minutes; Claude Code was paused, not finished." Never claim a finish that happened during sleep.
* NEXUS never changes power settings; at most it reads the lid action and says where to change it.

### D6. Wake word while the screen is off
* Not possible from true sleep on this hardware. What works: screen off and PC awake (verified in the log for the first minutes of standby).
* Optional "listening mode" setting, off by default: hold the system awake with the display off so the wake word keeps working. On mains this is indefinite; on battery Windows ends it after about 5 minutes. Estimated cost 2–6 W (an estimate, to be measured).
* Do not build a phone or earbud wake path until a probe shows Windows accepts it as a wake source.

## 5. Phases

1. **N0 (small, safe):** `agentNotices` setting and the single gate; one spoken line per finish; tests and mutation checks. Fixes the clutter on its own.
2. **N1:** voice command D1 (parser, confirmation, completion, cancel) on the existing watch runner; tests for phrasings and near-misses.
3. **N2:** D4 system-only hold behind a setting plus the screen-wake on finish; resume message (D5).
4. **N3:** listening mode (D6) and the battery/lid messages, after the live tests below.
5. **N4:** correct feature 193 (done in this change) and re-measure the locked-screen probe on this laptop.

## 6. Tests

* Parser: table of phrasings that match and near-misses that must not; a bare "keep the laptop awake" asks a question.
* Gate: with `quiet`, none of the four paths produces a toast, card or Windows toast; exactly one spoken line per finish; with a voice watch active, exactly one confirmation and one finish line.
* Mutation checks: remove the gate; remove the voice-watch exception; both must fail a test.
* Frontend settings round trip, IPC gate, dead-code ratchet.
* Live (owner, needs an admin terminal for `powercfg /requests`):
  * **T1** start a 10+ minute agent task; with only the system hold, let the screen time out and check the agent kept producing output with no gap (no Kernel-Power 506/507 in that window).
  * **T2** with the screen dark, when the Stop hook arrives does `ES_DISPLAY_REQUIRED` alone light the panel, or is the 1 px nudge needed?
  * **T3** Start > Sleep during an agent task: it pauses; NEXUS says so on resume.
  * **T4** read the lid action; close the lid for 2 minutes and look for a gap.
  * **T5** repeat T1 on battery and on mains and record battery drain per hour.
  * **T6** wake word at 1, 4 and 8 minutes into standby (expected: heard at 1 and 4, not at 8).

## 7. Open decisions for the owner

1. Default `quiet` for agent notices (recommended)?
2. Should the screen be allowed to go dark while an agent runs (needs T1), or stay on as today?
3. Cover every hooked agent (Claude, Codex, OpenCode, ...) with the same rules (recommended)?
4. Listening mode: wanted at all, given the battery cost?

## 8. Sources and what was verified

Hardware and log facts: read-only `powercfg /a`, `/query`, `/devicequery wake_armed`, `wake_programmable`, `Win32_Battery`, registry and `nexus.log` (2026-11-27). Not read (needs admin): `powercfg /requests`, `/waketimers`, `/sleepstudy`. From documentation, not measured: Modern Standby app suspension (Desktop Activity Moderator), power request limits (5 minutes on battery), voice activation requiring a driver keyword detector, wake timer behaviour. Microsoft Learn: Prepare software for Modern Standby; Delivering a great energy efficiency experience with Modern Standby; Modern Standby vs S3; Voice activation (drivers); Modern Standby wake sources.
