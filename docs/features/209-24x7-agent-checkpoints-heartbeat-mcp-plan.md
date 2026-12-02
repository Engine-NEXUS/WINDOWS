# 209 — 24/7 Personal Agent Plan (Checkpointing, Heartbeat Scheduler, Hybrid Memory, Bidirectional MCP & Unified Gateway)

> **Status:** Planning (2026-12-01)  
> **Source Video:** [How to Build a Personal AI Agent That Works 24/7 — Aish Reganti](https://youtu.be/3CxWXjuEtt4) (`https://www.youtube.com/watch?v=3CxWXjuEtt4`)  
> **Research Record:** [`docs/research/personal-ai-agent-24x7-aish-reganti-2026-12-01.md`](../research/personal-ai-agent-24x7-aish-reganti-2026-12-01.md)  
> **Related Plan:** [`docs/features/202-memory-core-loopholes-and-refactor-plan.md`](202-memory-core-loopholes-and-refactor-plan.md)

---

## 1. Goal

Bridge the specific architectural gaps identified between the **"Fuse" 24/7 Personal AI Agent blueprint** (`https://youtu.be/3CxWXjuEtt4`) and NEXUS today—**without** sacrificing NEXUS's low-RAM Rust core, offline-first privacy, or safety invariants:

```mermaid
flowchart LR
  P1["P1: SQLite Flow Checkpoints<br/>(crash-safe PENDING & nonces)"] --> P2["P2: 60s Heartbeat & Cron<br/>(unified scheduler + Morning Digest)"]
  P2 --> P3["P3: Hybrid Memory Search<br/>(FTS5 + tiny ONNX embeddings)"]
  P3 --> P4["P4: Bidirectional MCP + SKILL.md<br/>(vetted allowlist, no arbitrary shell)"]
  P4 --> P5["P5: Unified Channel Gateway<br/>(Desktop + Telegram + WhatsApp)"]
```

---

## 2. Phase Breakdown

### Phase P1 — Crash-Safe Workflow Checkpointing (`flows/` + `memcore`)
- **Problem:** `flows/live.rs` stores paused confirmation runs in an in-memory `PENDING` `HashMap`. Restarting NEXUS during a pending confirmation or slow step drops the workflow state.
- **Design:**
  1. Add a `flow_checkpoints` table to `memcore/store.rs` (`nonce TEXT PRIMARY KEY`, `flow_id TEXT`, `step_idx INTEGER`, `slots_json TEXT`, `values_json TEXT`, `trust_map_json TEXT`, `expires_at INTEGER`, `consumed INTEGER DEFAULT 0`).
  2. Persist on `stash()` and mark `consumed = 1` atomically inside a SQLite transaction on `take()`—preserving single-use replay protection across restarts.
  3. On boot, prune expired checkpoints (`> PENDING_TTL`) and optionally surface any unconsumed valid checkpoint as a silent reminder card (never auto-executing an `Irreversible` step after restart).
- **Files:** `src-tauri/src/flows/live.rs`, `src-tauri/src/memcore/store.rs`.

### Phase P2 — Unified 60-Second Heartbeat & Cron Scheduler
- **Problem:** Background watchers (`mailwatch`, `github_watch`, `deploy_watch`, `leavewatch`) run independent ad-hoc loops inside `memcore/`, and NEXUS has no user-configurable recurring routines (e.g. Morning Digest).
- **Design:**
  1. Create a lightweight `src-tauri/src/scheduler.rs` (one 60 s ticker, persisted `schedules` table in `memcore/store.rs` with `last_run_epoch` to avoid double-firing across sleep/wake).
  2. Support built-in safe triggers:
     - **Morning Digest** (active-at-desk check + `proactive_policy.rs` Medium/Low gate → Calendar today + Gmail deadlines + failed GitHub builds).
     - **Saved Safe Routines / Flows** (read-only or confirmation-gated; never auto-sends external messages unattended).
  3. Migrate ad-hoc watcher polling intervals into the unified heartbeat coordinator over time (`watchers/` split from `memcore/`).
- **Files:** `src-tauri/src/scheduler.rs`, `src-tauri/src/memcore/store.rs`, `src-tauri/src/proactive_policy.rs`.

### Phase P3 — Hybrid Semantic + FTS5 Memory (Links to Plan `202` M6)
- **Problem:** Lexical FTS5 + `synonyms.rs` still misses paraphrased queries when words don't overlap.
- **Design:**
  1. Execute Phase M6 from [`202-memory-core-loopholes-and-refactor-plan.md`](202-memory-core-loopholes-and-refactor-plan.md): run a ~20–30 MB quantized ONNX embedding model on `ort` (already in binary), store vectors inside encrypted `memcore.enc`, and rank via Reciprocal Rank Fusion (`FTS5 + cosine`).
  2. Apply utility-ranked selection for the 1,400-char profile (rendered in stable `id` order so LLM prefix caching hits) and off-lock atomic snapshot sealing.

### Phase P4 — Bidirectional MCP Server + Vetted `SKILL.md` Loader
- **Problem:** NEXUS is MCP client-only and hardcodes intents in `intent_parser.rs`.
- **Design:**
  1. **NEXUS MCP Server (Local Stdio / Token-Auth Loopback):** Expose read-only & policy-gated NEXUS capabilities (`get_active_context`, `search_memory_redacted`, `send_plain_notice`, `run_safe_uia_action`) so Claude Code / Codex / Antigravity can interoperate with NEXUS safely.
  2. **Vetted `SKILL.md` Loader (`agentskills.io` format):** Allow loading declarative `SKILL.md` workflows **strictly behind a signed/hashed allowlist** with `Risk` tags (`Read` / `Reversible` / `Irreversible`), never executing unvetted remote scripts (avoiding OpenClaw-style supply-chain exposure).

### Phase P5 — Unified Messaging Gateway (`Desktop` + `Telegram` + `WhatsApp`)
- **Problem:** `telegram.rs`, WhatsApp MCP, and desktop voice/text have separate entry points and partial policy coverage.
- **Design:**
  1. Define one normalized `InboundTurn { channel, sender_id, trust, text, reply_sink }` struct routed through `orchestrator::process_transcript` with channel-scoped `TurnOwnership`.
  2. Enforce identical `ActionSpec` risk gates and single-use confirmation nonces regardless of whether a request came from voice, Command Hub, or Telegram.

---

## 3. Non-Negotiable Safety Invariants
1. **No unattended irreversible side effects:** Cron/heartbeat triggers can prepare drafts, open briefings, or queue confirmation cards—they **never** bypass `whatsapp.send` / `action_kernel` confirmation gates.
2. **Untrusted channel isolation:** Inbound text from email, WhatsApp, or webhooks stays `Trust::Untrusted`; it can never alter schedules, add skills, or overwrite pinned `UserSaid` memory.
3. **Single-use checkpoint atomicity:** A persisted flow nonce consumed once in SQLite can never execute twice, even across crashes or duplicate clicks.
4. **RAM & battery budget:** Reuse `ort` and one 60 s heartbeat ticker—do not spawn heavy persistent Python/LangGraph runtimes.

---

## 4. Verification Plan
1. **Checkpointing (P1):** Unit + restart-simulation tests proving a `FlowRun` stashed before simulated restart resumes once on `"yes"`, refuses a second `"yes"` (`consumed = 1`), and expires cleanly after `PENDING_TTL`.
2. **Heartbeat (P2):** Clock-injected tests proving missed schedules during sleep/off hours coalesce into at most one run on wake and respect `proactive_policy` meeting/focus suppression.
3. **Memory Recall (P3):** Re-run `cargo test --lib --features custom-protocol,admin-brain -- recall_baseline --nocapture` targeting **20/20** held-out paraphrase hit@3 and `context_pack` p95 `<15 ms`.
4. **Security & Contracts (P4–P5):** Mutation tests confirming `Trust::Untrusted` inputs cannot schedule cron jobs or inject MCP/skill parameters, plus `check-ipc-contract.mjs` and `check-turn-ends.mjs` green.
