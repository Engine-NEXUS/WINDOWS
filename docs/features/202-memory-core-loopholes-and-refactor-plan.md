# 202 — Memory Core Loopholes, Optimization & Refactoring Plan

> **Status:** Analysis & Plan (2026-11-26)  
> **Scope:** `src-tauri/src/memcore/` (37 files), `src-tauri/src/memory.rs`, and `docs/memory-core/`

---

## 1. Loopholes & Weak Spots Found in Current Memory Core

| # | Loophole | Where It Happens | Impact |
|---|---|---|---|
| **1** | **Paraphrase / semantic recall gap** | `store.rs::search()` + `synonyms.rs` | `07-memory-v2-baseline.md` shows M1 still misses held-out paraphrases (`manager_name`, `nickname`, `hometown`) when words don't match static synonym groups. |
| **2** | **Age-only profile eviction** | `profile.rs` / `Store::pinned_user_facts` | Always-on profile (1,400-char cap) keeps facts by insertion age—new trivial facts can push out older critical facts (`allergies`, `diet`, `employer`). |
| **3** | **Monolithic blob + lock contention** | `memcore/mod.rs` (`with_store`), `store.rs` | Holding `Mutex<Store>` during full-DB AES-256-GCM serialization (`memcore.enc`) can stall `context_pack()` on voice turns while watchers flush; crashes before flush lose recent in-memory writes. |
| **4** | **Silent plaintext fallback & key duplication** | `crypto.rs`, `06-limits-risks-and-roadmap.md` | If OS keyring is unavailable/locked, `memcore.db` can fall back to plaintext; API keys are still duplicated in plaintext `settings.json` and keychain. |
| **5** | **Split correction learners** | `corrections.rs` vs `power_cmd` / `wa_open` | Legacy alias learners (`power_cmd::learn_pending_alias`, `wa_open::learn_alias`) bypass `memcore/corrections.rs` and cannot be inspected or forgotten from the Memory UI. |
| **6** | **Conflicting / truncated facts** | `store.rs` (`MAX_VALUE_CHARS = 500`) | Long facts are silently truncated at 500 chars; updated facts (e.g., *"moved to Bangalore"* vs old *"lives in Pune"*) can coexist unless keys match exactly. |
| **7** | **37-file architectural bloat** | `src-tauri/src/memcore/` | Storage/encryption is mixed with 5 background watchers (`mailwatch`, `github_watch`, `deploy_watch`, `leavewatch`, `wa`) and notification explainers (`explain.rs`, `mailwording.rs`, `briefing.rs`). |

---

## 2. Refactoring & Optimization Plan (M5 – M8)

### Phase M5: Clean Module Split (Storage vs. Watchers vs. Explainers)
- **Keep in `memcore/`:** `store.rs`, `crypto.rs`, `profile.rs`, `synonyms.rs`, `corrections.rs`, `routines.rs`, `hygiene.rs`, `restore.rs`, `mod.rs`.
- **Move to `watchers/`:** `mailwatch.rs`, `mailtriage.rs`, `github_watch.rs`, `deploy_watch.rs`, `leavewatch.rs`, `wa.rs`.
- **Move to `notify/`:** `explain.rs`, `mailwording.rs`, `briefing.rs` (unified behind one `PlainNotice` formatter for voice, toast, and sidebar).
- **Goal:** `memcore` becomes a pure, testable encrypted memory engine with zero network/polling code inside it.

### Phase M6: Hybrid Semantic + FTS5 Retrieval & Smart Profile Ranking
1. **Tiny Local Embeddings (`ort`):**
   - Run a small quantized ONNX embedding model (~20–30 MB, e.g., `all-MiniLM-L6-v2` int8) on `ort` (already in the binary, zero Python sidecar).
   - Store normalized `f32` vectors in a `fact_embeddings` table inside the encrypted SQLite store.
   - Combine `FTS5` + cosine similarity via **Reciprocal Rank Fusion (RRF)** so paraphrases (*"who do I report to"* → `manager_name`) hit reliably.
2. **Utility-Ranked Profile (While Preserving Prefix Cache):**
   - Score pinned facts by `uses * recency_weight + core_category_priority` to pick which facts enter the 1,400-char profile, then render them in **stable `id` order** so cloud LLM prefix caching still hits.
3. **Conflict / Supersede Resolution:**
   - When a new `UserSaid` fact is saved, check top-3 similar existing facts; if it updates the same attribute, mark the old fact `superseded_by = new_id` instead of keeping contradictory facts active.

### Phase M7: Non-Blocking Persistence & Security Hardening
1. **Off-Lock Snapshot Flush:**
   - Separate dirty-tracking from encryption/disk I/O: serialize/clone the SQLite snapshot inside a brief lock, then run `crypto::seal()` + atomic file write (`memcore.enc.tmp` → rename) on a background writer thread so `context_pack()` never waits on disk I/O.
2. **Hot/Cold Table Split:**
   - Keep `command_log` (3,000 rows) and `audit` (2,000 rows) trimmed/compact so `memcore.enc` stays small and fast to seal.
3. **Keyring Guard & Settings Cleanup:**
   - Never silently fall back to plaintext `memcore.db` without an explicit warning banner + user opt-in; complete removing duplicated API keys from plaintext `settings.json`.

### Phase M8: Unified Corrections & Transparent Explanations
1. **Unify Legacy Learners:** Migrate `power_cmd::learn_pending_alias` and `wa_open::learn_alias` into `memcore/corrections.rs` so the Memory page is the single source of truth for all learned words.
2. **User-Facing Transparency Commands:**
   - *"What do you remember about X?"* → returns exact source, trust level, and last-used date.
   - *"Why did you tell me that?"* → reads the last `proactive_policy` decision + `PlainNotice` reason in one plain sentence.

---

## 3. Verification Gates
1. **Recall Benchmark:** Re-run `cargo test --lib --features custom-protocol,admin-brain -- recall_baseline --nocapture` and target **20/20** on held-out paraphrases while keeping `context_pack` p95 `<15 ms`.
2. **Contention Test:** Verify `context_pack()` p99 stays `<10 ms` even while background watchers trigger a `memcore.enc` flush on a 2,000-record store.
3. **Security & Wipe Test:** Verify crypto-erase (`forget everything`) rotates the key, clears `fact_embeddings` + `corrections`, and leaves zero plaintext `.db` artifacts when keyring is healthy.
