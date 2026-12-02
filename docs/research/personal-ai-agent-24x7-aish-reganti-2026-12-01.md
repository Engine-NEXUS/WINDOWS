# Research: Building a 24/7 Personal AI Agent ("Fuse" Blueprint) vs. NEXUS

- **Video:** [How to Build a Personal AI Agent That Works 24/7](https://youtu.be/3CxWXjuEtt4) (`https://www.youtube.com/watch?v=3CxWXjuEtt4`)
- **Creator:** Aish Reganti ([`@aish_reganti`](https://www.youtube.com/@aish_reganti))
- **Reference Architecture in Video:** "Fuse" (a 24/7 personal AI agent blueprint)
- **Date Analysed:** 2026-12-01
- **Method & Honesty Note:** Video title and creator were verified via YouTube oEmbed metadata (`https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v=3CxWXjuEtt4&format=json`); architectural topic coverage is synthesized from publicly indexed video summaries and Aish Reganti's published agent engineering materials alongside a direct code inspection of NEXUS (`src-tauri/src/`).

---

## 1. Executive Summary

Most desktop/voice AI projects stop at a stateless **request → LLM → reply** wrapper. The video's **"Fuse"** blueprint focuses on what it actually takes to turn an assistant into a **24/7 reliable personal agent**:

1. **Structured Identity & Multi-Tier Long-Term Memory** (profile + long-term files + daily logs + semantic retrieval).
2. **Modular Tooling via MCP & Reusable Skills** (connecting apps without hardcoding every adapter).
3. **Persistent Execution & Checkpointing** (background workers, queues, and persisted execution snapshots so restarts never lose state or repeat irreversible actions).
4. **24/7 Proactivity** (heartbeats, cron schedules, and event triggers rather than polling-nothing or spamming notifications).
5. **Unified Multi-Channel Gateway** (consistent identity and thread state across messaging platforms like Slack/WhatsApp and the local desktop).
6. **Production Readiness, Security & Reliability** (bounding untrusted inputs, avoiding duplicate side effects, and recovering from crashes).

NEXUS already **beats** typical personal-agent blueprints on **voice latency/privacy (`memcore.enc` AES-256-GCM, `proactive_policy.rs`, Windows UIA + `action_kernel`)**, while trailing specifically on **persistent flow checkpointing, a general heartbeat/cron scheduler, local semantic embeddings, bidirectional MCP, and a unified messaging gateway**.

---

## 2. Pillar-by-Pillar Deep Dive: "Fuse" vs. NEXUS Today

### Pillar 1 — Identity & Multi-Tier Long-Term Memory
- **What the video prescribes:**
  - Never dump unbounded raw chat transcripts into the prompt.
  - Maintain explicit tiers: a compact **user profile**, curated **long-term memory**, **daily episodic logs**, and **embedding-based retrieval** so paraphrased questions still hit relevant facts.
- **What NEXUS has today:**
  - [`src-tauri/src/memcore/store.rs`](../../src-tauri/src/memcore/store.rs) + [`crypto.rs`](../../src-tauri/src/memcore/crypto.rs): Bundled SQLite FTS5 held in memory and sealed to `memory/memcore.enc` (AES-256-GCM via `ring`, key in Windows Credential Manager).
  - 7 strict tiers (`fact`, `episode`, `resume`, `slot`, `mail`, `person`, `chat`) with trust tags (`UserSaid`, `UserOwned`, `Derived`, `Untrusted`), PII redaction, and a 7-day cloud egress log.
  - `context_pack(query, 2600)` caps cloud memory egress at 2,600 chars (1,400-char always-on profile + ranked hits).
- **Exact Gap in NEXUS:**
  - Retrieval is still **lexical FTS5 + static synonym groups** (`synonyms.rs`). Paraphrases outside those hand-coded synonym tables still miss ([`docs/memory-core/07-memory-v2-baseline.md`](../memory-core/07-memory-v2-baseline.md)).
  - Profile eviction is age-only rather than utility-ranked, and `memcore/` contains 37 mixed files (storage + pollers + notification wording) as audited in [`docs/features/202-memory-core-loopholes-and-refactor-plan.md`](../features/202-memory-core-loopholes-and-refactor-plan.md).

---

### Pillar 2 — Connecting Applications (Tools, Skills & MCP)
- **What the video prescribes:**
  - Standardize external integrations behind **MCP (Model Context Protocol)** and declarative skills so adding a new app or workflow does not require rewriting core orchestration code.
- **What NEXUS has today:**
  - [`src-tauri/src/mcp_client.rs`](../../src-tauri/src/mcp_client.rs): Client support for local MCP bridges (WhatsApp, Swiggy, Amazon).
  - [`src-tauri/src/intent_parser.rs`](../../src-tauri/src/intent_parser.rs) (~548 KB) + [`src-tauri/src/center/`](../../src-tauri/src/center): Deterministic rules and 17 typed `CenterId` families.
  - [`src-tauri/src/flows/`](../../src-tauri/src/flows/mod.rs): Declarative JSON workflow definitions over typed capabilities (`mail.check`, `mail.extract_place`, `whatsapp.send`, `maps.open_route`).
- **Exact Gap in NEXUS:**
  - **MCP is one-way (client-only):** NEXUS cannot yet act as a local **MCP Server** to expose its Windows UIA control, `action_kernel`, `notify_hub`, or `memcore` context to external coding agents (Claude Code, Codex, Antigravity).
  - **No `SKILL.md` loader:** Every new intent or integration still swells `intent_parser.rs` / `orchestrator.rs` instead of loading vetted, permission-scoped `agentskills.io` `SKILL.md` packages.

---

### Pillar 3 — Persistent Execution & Checkpointing
- **What the video prescribes:**
  - Long-running or multi-step agents must persist **checkpoints** of their execution state (step index, inputs, pending approvals) in durable storage.
  - If the app crashes, restarts, or hits a network drop mid-workflow, it must resume cleanly or expire safely **without duplicating irreversible actions** (e.g., double-sending a message or double-charging).
- **What NEXUS has today:**
  - [`src-tauri/src/flows/live.rs`](../../src-tauri/src/flows/live.rs): Single-use 16-byte random confirmation tokens (`PENDING_TTL = 600 s`), taint-checking (`Trust::Untrusted` cannot fill `recipient` or `number`), and per-capability timeouts (`15 s` / `30 s`).
  - [`src-tauri/src/agent_lifecycle.rs`](../../src-tauri/src/agent_lifecycle.rs): Sealed completion receipts for coding-agent watches survive restarts.
- **Exact Gap in NEXUS:**
  - `PENDING` in `flows/live.rs` is an **in-memory `Lazy<Mutex<HashMap<String, Pending>>>`**. If NEXUS restarts or updates while a flow is waiting on `"yes"` (or mid-step), the paused `FlowRun` is lost permanently.
  - Non-flow multi-step `command_center` plans also have no SQLite checkpoint table.

---

### Pillar 4 — 24/7 Proactivity (Heartbeats, Triggers & Interruption Control)
- **What the video prescribes:**
  - Combine scheduled **heartbeats** (periodic wake-ups to inspect unread items, deadlines, and tasks), **cron jobs** (morning digests, recurring checks), and **event triggers** with a decision layer that decides whether to act silently or notify the user.
- **What NEXUS has today:**
  - [`src-tauri/src/proactive_policy.rs`](../../src-tauri/src/proactive_policy.rs): Industry-grade interruption economics (`Low`/`Medium`/`High`/`Critical`, 30 s idle gate for Medium, meeting mute + Critical override, 20 s min gap, 6/hr cap, 5-min event-key cooldown with backlog aggregation).
  - [`src-tauri/src/notify_brain.rs`](../../src-tauri/src/notify_brain.rs): State machine (`ok` / `failing` / `still failing` / `fixed`) with 6 h nag interval and 12 h forget.
  - Separate background pollers inside `memcore/` (`mailwatch.rs`, `github_watch.rs`, `deploy_watch.rs`, `leavewatch.rs`) and `webhook.rs` (`127.0.0.1:39220`).
- **Exact Gap in NEXUS:**
  - **No unified Heartbeat / Cron Scheduler:** Watchers run independent ad-hoc loops inside `memcore/`, and users cannot define recurring scheduled routines (e.g., *"Every weekday at 9:00 AM give me a Morning Digest of calendar + deadlines + failed builds"* or *"Every evening at 7:00 PM check PR reviews"*).

---

### Pillar 5 — Unified Multi-Channel Communication Gateway
- **What the video prescribes:**
  - Treat communication surfaces (desktop UI, Slack, WhatsApp, etc.) as adapters over **one unified gateway** that maps incoming messages to the same user identity, memory, safety policy, and active task thread.
- **What NEXUS has today:**
  - Desktop Voice / Text (`orchestrator.rs`)
  - Telegram remote bridge ([`src-tauri/src/telegram.rs`](../../src-tauri/src/telegram.rs))
  - WhatsApp send/watch via local MCP bridge ([`src-tauri/src/memcore/wa.rs`](../../src-tauri/src/memcore/wa.rs), [`flows/live.rs`](../../src-tauri/src/flows/live.rs))
- **Exact Gap in NEXUS:**
  - Desktop voice, Telegram, and WhatsApp don't share a single unified `ChannelMessage` → `SessionRouter` → `TurnOwnership` gateway, so cross-channel continuity (starting a task on desktop, approving or checking status from phone) is fragmented.

---

## 3. Architectural Comparison Matrix

| Dimension | "Fuse" Video Blueprint | NEXUS Today | Priority to Close Gap |
|---|---|---|---|
| **On-device Voice & OS Control** | Not the primary focus | **Strong** (openWakeWord, Silero VAD, Smart Turn, AEC3, Windows UIA, Action Kernel) | Keep & protect |
| **Memory Privacy & Encryption** | Profiles + memory files + vectors | **Ahead** (AES-256-GCM SQLite, PII filter, 7-day egress audit log) | Keep & protect |
| **Semantic Memory Recall** | Vector embeddings + structured tiers | Lexical FTS5 + static synonyms only (`memcore`) | **High** (Plan `202` M6) |
| **Workflow Checkpointing** | Persisted state snapshots (crash-safe) | In-memory `PENDING` map in `flows/live.rs` | **High** (Plan `209` P1) |
| **Heartbeat & Cron Scheduler** | Unified 24/7 heartbeat + cron tasks | Scattered watchers in `memcore/`, no user cron | **High** (Plan `209` P2) |
| **MCP & Skills Ecosystem** | Modular MCP + declarative skills | Client-only MCP; hardcoded `intent_parser.rs` | **Medium** (Plan `209` P4) |
| **Multi-Channel Gateway** | Unified gateway (Slack/WhatsApp/etc.) | Separate `telegram.rs`, WhatsApp MCP, desktop | **Medium** (Plan `209` P5) |

---

## 4. Recommended Adoption Order for NEXUS

1. **Follow-up Plan Document:** See [`209-24x7-agent-checkpoints-heartbeat-mcp-plan.md`](../features/209-24x7-agent-checkpoints-heartbeat-mcp-plan.md) for the exact phased design, Rust schema/module targets, safety invariants, and verification gates.
2. **Guardrails to Preserve:** Never compromise NEXUS's core invariants (`Trust::Untrusted` taint barrier, confirmation-before-send, `.nexus-trash` quarantine, `proactive_policy` interruption caps, and keeping idle RAM lightweight without heavy Python sidecars).
