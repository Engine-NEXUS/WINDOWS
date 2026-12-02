//! Live execution of flows (plan 193).
//!
//! `try_run` is called by the orchestrator for every turn. A sentence that routes to a flow runs for real only
//! when the setting `flowsLive` is on; otherwise the router just logs what it would do (shadow mode).
//!
//! Confirmation reuses the existing machinery instead of adding a new IPC command: before the first side effect
//! the flow emits the normal `Confirm` event (sidebar card + spoken yes/no window). Its payload is
//! `{"kind":"mcp","server":"nexus-flow","tool":<capability>,"params":{"nonce":<one-time token>}}`. The paused
//! flow itself never leaves Rust: it waits in `PENDING` under that token. `orchestrator_mcp_confirm` hands a
//! `nexus-flow` payload to `resume`, which takes the flow out of the map (so a second "yes" finds nothing and
//! cannot send twice) and refuses anything older than ten minutes. A "no" discards it.
//!
//! The waiting flow is also kept in the encrypted memory store (plan 210 P1), so a restart does not lose it. The
//! store's row decides who may run it: the claim is written to disk before the first step runs. After a restart a
//! waiting flow comes back as a silent card to click; one that was already approved is only reported, never rerun.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use tauri::{AppHandle, Manager, Runtime};

use super::{builtin, FlowRun, Next, Route, SavedRun, Value};
use crate::memcore::store::{CheckpointRow, Claim, Trust, CHECKPOINT_PENDING};
use crate::orchestrator::{self, OrchestratorEvent, ProcessResult, Subsystem};
use crate::voice_profile::TurnOwnership;

/// The `server` name that marks a confirmation payload as a flow's.
pub const CONFIRM_SERVER: &str = "nexus-flow";

/// How long a read-back stays answerable. After that a "yes" does nothing and NEXUS says so.
const PENDING_TTL: Duration = Duration::from_secs(600);

// ─── Paused flows, kept in Rust ────────────────────────────────────────

struct Pending {
    run: FlowRun,
    created: Instant,
    /// The app data folder whose store holds this flow; `None` = only memory holds it.
    store: Option<PathBuf>,
}

static PENDING: Lazy<Mutex<HashMap<String, Pending>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// Tokens made by this run. The start-up recovery is about earlier runs only: it must not touch a flow started in
/// the seconds before it, least of all one that is sending right now.
static OWN: Lazy<Mutex<HashSet<String>>> = Lazy::new(|| Mutex::new(HashSet::new()));

enum Taken {
    /// Run it; the second part is the folder whose store must hear how it ended.
    Ready(FlowRun, Option<PathBuf>),
    Expired,
    /// Unknown, already used, or discarded: the caller stays silent (a double click must not talk over "Sent").
    Unknown,
    /// The yes could not be recorded, so nothing was done.
    NotSafe,
}

/// 128 random bits. `None` when the system cannot give them: a guessable token is worse than no confirmation.
fn new_nonce() -> Option<String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0u8; 16];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Write the waiting run to the store. `false`: it lives in memory only (memory off, no encryption, or no disk).
fn persist(dir: &Path, nonce: &str, run: &FlowRun) -> bool {
    let saved = run.save();
    let Ok(run_json) = serde_json::to_string(&saved) else { return false };
    let row = CheckpointRow {
        nonce: nonce.to_string(),
        flow_id: saved.flow_id().to_string(),
        flow_hash: saved.flow_hash().to_string(),
        state: CHECKPOINT_PENDING.to_string(),
        run_json,
        created: unix_now(),
    };
    crate::memcore::with_store(dir, |s| s.checkpoint_put(&row)).unwrap_or(false)
}

fn stash_at(dir: Option<&Path>, run: FlowRun, created: Instant) -> Option<String> {
    let nonce = new_nonce()?;
    OWN.lock().unwrap_or_else(|e| e.into_inner()).insert(nonce.clone());
    let store = dir.filter(|d| persist(d, &nonce, &run)).map(Path::to_path_buf);
    let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|_, p| p.created.elapsed() <= PENDING_TTL);
    g.insert(nonce.clone(), Pending { run, created, store });
    Some(nonce)
}

fn stash(dir: Option<&Path>, run: FlowRun) -> Option<String> {
    stash_at(dir, run, Instant::now())
}

/// Take a paused flow. A token works once: for a stored flow the store's claim decides, and it is on disk before
/// `Ready` comes back.
fn take(nonce: &str) -> Taken {
    // the lock is held across the claim, so two answers arriving together cannot both get it
    let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(p) = g.remove(nonce) else { return Taken::Unknown };
    let Some(dir) = p.store.clone() else {
        return if p.created.elapsed() > PENDING_TTL { Taken::Expired } else { Taken::Ready(p.run, None) };
    };
    match crate::memcore::with_store(&dir, |s| s.checkpoint_claim(nonce, unix_now(), PENDING_TTL.as_secs() as i64)) {
        Some(Claim::Claimed(_)) => Taken::Ready(p.run, Some(dir)),
        Some(Claim::Expired) => Taken::Expired,
        // already claimed, or erased ("forget everything")
        Some(Claim::NotPending | Claim::Unknown) => Taken::Unknown,
        Some(Claim::NotDurable) | None => {
            g.insert(nonce.to_string(), p);
            Taken::NotSafe
        }
    }
}

/// Tell the store how a claimed flow ended. A send without a clear answer is kept to be mentioned after a restart.
fn settle(dir: &Path, nonce: &str, unclear: bool) {
    let written = crate::memcore::with_store(dir, |s| {
        if unclear {
            s.checkpoint_mark_unconfirmed(nonce, unix_now())
        } else {
            s.checkpoint_delete(nonce)
        }
    });
    if written != Some(true) {
        tracing::warn!("[FLOW] the checkpoint could not be updated; after a restart it is reported as unclear");
    }
}

/// The user said no (or the card was dismissed): forget the paused flow.
pub(crate) fn discard(nonce: &str) {
    let removed = PENDING.lock().unwrap_or_else(|e| e.into_inner()).remove(nonce);
    if let Some(dir) = removed.and_then(|p| p.store) {
        if crate::memcore::with_store(&dir, |s| s.checkpoint_delete(nonce)) != Some(true) {
            tracing::warn!("[FLOW] the refused confirmation could not be removed from disk");
        }
    }
}

// ─── After a restart ───────────────────────────────────────────────────

/// What the stored rows mean at start-up.
#[derive(Default)]
struct Recovered {
    /// The newest flow still waiting for a yes: (token, the question).
    card: Option<(String, String)>,
    /// An approved send whose end is not known.
    unclear_send: bool,
}

const UNCLEAR_AFTER_RESTART: &str =
    "Before I restarted I was sending a WhatsApp message and don't know whether it went, sir. Please check WhatsApp before asking again.";

/// Read what a restart left behind. Nothing runs here: waiting flows are only put back to wait.
fn recover(dir: &Path, now: i64) -> Recovered {
    let rows = crate::memcore::with_store(dir, |s| {
        s.checkpoint_sweep(now, PENDING_TTL.as_secs() as i64);
        s.checkpoint_rows()
    })
    .unwrap_or_default();
    let mut out = Recovered::default();
    // newest first: only one card can be shown
    for row in rows.into_iter().rev() {
        if OWN.lock().unwrap_or_else(|e| e.into_inner()).contains(&row.nonce) {
            continue;
        }
        let waiting = row.state == CHECKPOINT_PENDING;
        let restored = (waiting && out.card.is_none())
            .then(|| serde_json::from_str::<SavedRun>(&row.run_json).ok())
            .flatten()
            .and_then(|saved| FlowRun::restore(saved, builtin()));
        if let Some(run) = restored {
            if let Next::Confirm { read_back, .. } = run.next_action() {
                PENDING
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(row.nonce.clone(), Pending { run, created: Instant::now(), store: Some(dir.to_path_buf()) });
                out.card = Some((row.nonce, read_back));
                continue;
            }
        }
        if !waiting {
            // only a flow with a send leaves something to check
            out.unclear_send |= builtin()
                .iter()
                .any(|f| f.id == row.flow_id && f.steps.iter().any(|s| s.cap == "whatsapp.send"));
        }
        crate::memcore::with_store(dir, |s| s.checkpoint_delete(&row.nonce));
    }
    out
}

/// What the confirmation card and the frontend hand back to `orchestrator_mcp_confirm`.
fn pending_payload(cap: &str, nonce: &str) -> serde_json::Value {
    serde_json::json!({
        "kind": "mcp",
        "server": CONFIRM_SERVER,
        "tool": cap,
        "params": { "nonce": nonce },
        "transcript": "",
    })
}

/// A little after start-up: show a waiting confirmation again as a silent card (no speech, no microphone), and say
/// once if an approved send may not have finished.
pub(crate) fn restore_after_start<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let Ok(dir) = app.path().app_data_dir() else { return };
        let found = recover(&dir, unix_now());
        if found.unclear_send {
            crate::proactive_policy::submit(
                &app,
                format!("flow_unclear_{}", unix_now()),
                UNCLEAR_AFTER_RESTART.to_string(),
                crate::google::types::AlertUrgency::High,
            );
        }
        let Some((nonce, question)) = found.card else { return };
        let cap = PENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&nonce)
            .and_then(|p| match p.run.next_action() {
                Next::Confirm { cap, .. } => Some(cap),
                _ => None,
            });
        let Some(cap) = cap else { return };
        let payload = serde_json::json!({
            "requestId": format!("flow-restored-{}", unix_now()),
            "prompt": question,
            "command": pending_payload(cap, &nonce),
        });
        tracing::info!("[FLOW] a confirmation from before the restart is waiting on a card");
        if let Err(e) = crate::commands::show_sidebar_with_confirmation(app.clone(), "Action Confirmation".to_string(), question, payload).await {
            tracing::warn!("[FLOW] the restored confirmation card failed to open: {e}");
        }
    });
}

// ─── Entry points ──────────────────────────────────────────────────────

fn flag<R: Runtime>(app: &AppHandle<R>, key: &str, default: bool) -> bool {
    app.path().app_data_dir().map(|d| crate::memcore::flag(&d, key, default)).unwrap_or(default)
}

fn value(text: String, trust: Trust, origin: &str) -> Value {
    Value { text, trust, origin: origin.to_string() }
}

enum Outcome {
    /// Finished (or stopped): say this.
    Say(String),
    /// A confirmation was shown; the turn continues in `resume`.
    Asked,
    /// The user said stop: end the turn without speaking over them.
    Stopped,
}

/// The saved contact for a spoken name: (name as saved, WhatsApp number). Several matches or none is an error
/// line to speak, never a guess: a message that cannot be undone goes only to a number NEXUS can name.
fn resolve_contact(dir: &std::path::Path, spoken: &str) -> Result<(String, String), String> {
    use crate::contacts_book::{self, Lookup};
    use crate::live::commands::wa_open;
    if let Some(number) = wa_open::learned_phone(dir, spoken) {
        return Ok((spoken.to_string(), number));
    }
    let no_number = || {
        format!("I don't have a number for {spoken}, sir. Say remember that wa phone {spoken} is the number, or import your contacts, then ask again.")
    };
    let book = contacts_book::load(dir);
    if book.is_empty() {
        return Err(no_number());
    }
    let learned = wa_open::learned_aliases(dir, spoken);
    match contacts_book::lookup(&book, &wa_open::name_candidates(spoken, &learned)) {
        Lookup::One { name, number } => wa_open::normalize_phone(&number).map(|n| (name, n)).ok_or_else(no_number),
        Lookup::Ambiguous(names) => Err(format!("I have more than one {spoken} in your contacts, sir: {}. Say the full name.", names.join(", "))),
        Lookup::None => Err(no_number()),
    }
}

// ─── Follow-up questions ("What should the message say?") ─────────────

/// A flow waiting for one more answer from the user.
struct SlotWait {
    flow_id: String,
    slots: BTreeMap<String, String>,
    missing: Vec<String>,
    created: Instant,
}

static SLOT_WAIT: Lazy<Mutex<Option<SlotWait>>> = Lazy::new(|| Mutex::new(None));

/// How long a follow-up question stays open.
const SLOT_TTL: Duration = Duration::from_secs(90);

fn ask_for(slot: &str) -> String {
    match slot {
        "body" => "What should the message say, sir?".into(),
        "contact" => "Who should I send it to, sir?".into(),
        _ => "I need one more detail, sir. What is it?".into(),
    }
}

/// Called early on every turn: if a flow asked a follow-up question, this reply answers it. `None` = nothing was
/// waiting (or the reply is a new workflow sentence, which then routes normally).
pub(crate) async fn try_fill_slot<R: Runtime>(app: &AppHandle<R>, transcript: &str, ownership: TurnOwnership) -> Option<Result<ProcessResult, String>> {
    let wait = {
        let mut g = SLOT_WAIT.lock().unwrap_or_else(|e| e.into_inner());
        match g.take() {
            Some(w) if w.created.elapsed() <= SLOT_TTL => w,
            _ => return None,
        }
    };
    if matches!(ownership, TurnOwnership::Uncertain | TurnOwnership::Rejected) {
        tracing::info!("[FLOW] follow-up answer ignored: not clearly the owner's voice");
        return None;
    }
    if super::is_cancel_reply(transcript) {
        let (request_id, _) = orchestrator::install_new_request(Subsystem::Mcp);
        return Some(orchestrator::say_and_finish(app, request_id, "Okay, I won't do it, sir.".into()));
    }
    if !matches!(super::route(transcript, builtin(), true), Route::NotAFlow) {
        return None;
    }
    let flow = builtin().iter().find(|f| f.id == wait.flow_id)?.clone();
    let slot = wait.missing.first()?.clone();
    let Some(answer) = super::answer_for(&slot, transcript) else {
        let (request_id, _) = orchestrator::install_new_request(Subsystem::Mcp);
        return Some(orchestrator::say_and_finish(app, request_id, "I didn't catch that, sir, so I haven't done anything.".into()));
    };
    let mut slots = wait.slots;
    slots.insert(slot.clone(), answer);
    let missing = super::missing_for(&flow, &slots);
    tracing::info!("[FLOW] follow-up answer filled slot={slot} flow={}", flow.id);
    Some(start(app, flow, slots, missing, ownership).await)
}

// ─── Entry point ───────────────────────────────────────────────────────

/// Ask the user's own BYOK cloud model which workflow a reworded sentence means (layer 3). Only the sentence and the
/// flow descriptions are sent; the reply is checked against the user's words before anything is used.
async fn cloud_choose<R: Runtime>(app: &AppHandle<R>, transcript: &str) -> Option<(String, BTreeMap<String, String>)> {
    let keys = crate::router::read_provider_keys(app);
    if keys.groq.is_empty() && keys.gemini.is_empty() && keys.cerebras.is_empty() {
        return None;
    }
    let client = crate::stt::shared_client();
    let system = super::chooser_system(builtin());
    let reply = tokio::time::timeout(Duration::from_secs(4), crate::router::route_with_system(&system, transcript, 120, &keys, &client))
        .await
        .ok()
        .flatten()?;
    let choice = super::parse_choice(&reply.text, transcript, builtin());
    tracing::info!("[FLOW] cloud chooser ({:?}) -> {:?}", reply.provider, choice.as_ref().map(|(id, s)| (id.clone(), s.keys().cloned().collect::<Vec<_>>())));
    choice
}

/// Called once per turn. `None` = not a flow (or shadow mode): carry on with the normal pipeline.
pub(crate) async fn try_run<R: Runtime>(app: &AppHandle<R>, transcript: &str, ownership: TurnOwnership) -> Option<Result<ProcessResult, String>> {
    let split_and = flag(app, "flowsAndSplit", true);
    let live = flag(app, "flowsLive", false);
    let (id, slots, layer) = match super::route(transcript, builtin(), split_and) {
        Route::Flow { id, slots, .. } => (id, slots, "L1"),
        Route::NotAFlow => {
            if !live || !flag(app, "flowsCloudChooser", false) || !super::worth_asking_cloud(transcript) {
                return None;
            }
            let (id, slots) = cloud_choose(app, transcript).await?;
            (id, slots, "L3")
        }
    };
    if !live {
        super::shadow(transcript, split_and);
        return None;
    }
    let flow = builtin().iter().find(|f| f.id == id)?.clone();
    let missing = super::missing_for(&flow, &slots);
    tracing::info!("[FLOW] live route layer={layer} chosen={id} slots={:?} missing={missing:?} owner={}", slots.keys().collect::<Vec<_>>(), ownership.as_str());
    Some(start(app, flow, slots, missing, ownership).await)
}

/// Start (or continue) a flow: owner check, follow-up question for a missing detail, contact lookup, then run.
async fn start<R: Runtime>(
    app: &AppHandle<R>,
    flow: super::Flow,
    mut slots: BTreeMap<String, String>,
    missing: Vec<String>,
    ownership: TurnOwnership,
) -> Result<ProcessResult, String> {
    let (request_id, cancel) = orchestrator::install_new_request(Subsystem::Mcp);
    // A workflow can end in something that cannot be undone, so a voice that is not clearly the owner's
    // does not start one (the same rule the other side-effect paths use).
    if matches!(ownership, TurnOwnership::Uncertain | TurnOwnership::Rejected) {
        return orchestrator::say_and_finish(app, request_id, "I couldn't be sure that was you, sir, so I haven't started that. Please ask again.".into());
    }
    if let Some(slot) = missing.first() {
        *SLOT_WAIT.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(SlotWait { flow_id: flow.id.clone(), slots, missing: missing.clone(), created: Instant::now() });
        return orchestrator::speak_prompt_and_hold(app, ask_for(slot), slot.clone()).await;
    }
    if flow.slots.iter().any(|s| s.name == "contact_number") {
        let spoken = slots.get("contact").cloned().unwrap_or_default();
        let Ok(dir) = app.path().app_data_dir() else {
            return orchestrator::say_and_finish(app, request_id, "I couldn't open my memory, sir.".into());
        };
        match resolve_contact(&dir, &spoken) {
            Ok((name, number)) => {
                slots.insert("contact".into(), name);
                slots.insert("contact_number".into(), number);
            }
            Err(line) => return orchestrator::say_and_finish(app, request_id, line),
        }
    }
    match drive(app, FlowRun::new(flow, &slots), request_id.clone(), cancel, Vec::new()).await {
        Outcome::Say(text) => orchestrator::say_and_finish(app, request_id, text),
        // an empty line ends the turn without speech
        Outcome::Stopped => orchestrator::say_and_finish(app, request_id, String::new()),
        Outcome::Asked => Ok(ProcessResult { request_id, subsystem: Subsystem::Mcp, handled_locally: false }),
    }
}

fn finish<R: Runtime>(app: &AppHandle<R>, request_id: &str, text: String) {
    orchestrator::emit(app, &OrchestratorEvent::Result { text, request_id: request_id.to_string(), analysis: None, dialog_state: None });
    orchestrator::emit(app, &OrchestratorEvent::Done { request_id: request_id.to_string() });
    orchestrator::clear_active_request(request_id);
}

/// The user said yes (`orchestrator_mcp_confirm` hands the payload over). Only the one-time token comes back
/// from the frontend; everything else was kept here.
pub(crate) async fn resume<R: Runtime>(app: &AppHandle<R>, request_id: String, params: serde_json::Value) -> Result<serde_json::Value, String> {
    let nonce = params.get("nonce").and_then(|v| v.as_str()).unwrap_or("");
    match take(nonce) {
        Taken::NotSafe => {
            tracing::warn!("[FLOW] confirmation not recorded on disk, nothing was done");
            finish(app, &request_id, "I couldn't safely record that, sir, so I didn't do it. Please try again.".into());
            Ok(serde_json::json!({ "ok": false, "notSafe": true }))
        }
        Taken::Unknown => {
            tracing::info!("[FLOW] confirmation ignored: nothing is waiting for it (already used, discarded or unknown)");
            Ok(serde_json::json!({ "ok": false, "unknown": true }))
        }
        Taken::Expired => {
            tracing::info!("[FLOW] confirmation expired, nothing was done");
            finish(app, &request_id, "That was a while ago, sir, so I didn't do it. Ask me again.".into());
            Ok(serde_json::json!({ "ok": false, "expired": true }))
        }
        Taken::Ready(mut run, store) => {
            // checked again: a card restored after a restart may find the bridge gone
            if let Next::Confirm { cap, .. } = run.next_action() {
                if let Err(line) = precheck(cap).await {
                    if let Some(dir) = &store {
                        settle(dir, nonce, false);
                    }
                    finish(app, &request_id, line);
                    return Ok(serde_json::json!({ "ok": false }));
                }
            }
            let sends = run.waiting_inputs().is_some_and(|i| i.contains_key("number"));
            run.approve();
            tracing::info!("[FLOW] confirmed, resuming");
            // A fresh cancel flag under the same request id: "stop" from here on reaches the remaining steps.
            let cancel = orchestrator::install_new_request_with_id(request_id.clone(), Subsystem::Mcp);
            let outcome = drive(app, run, request_id.clone(), cancel, Vec::new()).await;
            if let Some(dir) = &store {
                // a stop during a send, or an answer that never came, leaves it unknown whether the message went
                let unclear = match &outcome {
                    Outcome::Say(text) => text.contains(&crate::mcp_client::unconfirmed_reason(crate::mcp_client::McpServer::WhatsApp)),
                    Outcome::Stopped => sends,
                    Outcome::Asked => false,
                };
                settle(dir, nonce, unclear);
            }
            match outcome {
                Outcome::Say(text) => finish(app, &request_id, text),
                Outcome::Stopped => {
                    orchestrator::emit(app, &OrchestratorEvent::Done { request_id: request_id.clone() });
                    orchestrator::clear_active_request(&request_id);
                }
                Outcome::Asked => {}
            }
            Ok(serde_json::json!({ "ok": true }))
        }
    }
}

/// Per-capability execution timeout so a hung network/bridge call never stalls a flow forever.
fn cap_timeout_for(cap: &str) -> Duration {
    match cap {
        // longer than the request's own 30 s, so the request says what happened before the step gives up
        "whatsapp.send" => Duration::from_secs(45),
        _ => Duration::from_secs(15),
    }
}

/// A send is being put up for approval: an older stored attempt of it must not run meanwhile.
fn supersede_waiting_send(run: &FlowRun) {
    let Some(inputs) = run.waiting_inputs() else { return };
    let text = |k: &str| inputs.get(k).map(|v| v.text.clone()).unwrap_or_default();
    if inputs.contains_key("number") {
        crate::orchestrator::supersede_mcp_retry(
            crate::mcp_client::McpServer::WhatsApp,
            "send_message",
            &serde_json::json!({ "recipient": text("number"), "message": text("body") }),
        );
    }
}

/// Why a step that ran past its limit failed. A send may still have gone.
fn timed_out_reason(cap: &str) -> String {
    if cap == "whatsapp.send" {
        crate::mcp_client::unconfirmed_reason(crate::mcp_client::McpServer::WhatsApp)
    } else {
        format!("{cap} timed out")
    }
}

async fn drive<R: Runtime>(app: &AppHandle<R>, mut run: FlowRun, request_id: String, cancel: Arc<AtomicBool>, mut said: Vec<String>) -> Outcome {
    let stopped = |run: &FlowRun| {
        tracing::info!("[FLOW] {}", run.stopped_line());
        Outcome::Stopped
    };
    loop {
        if cancel.load(Ordering::Relaxed) {
            return stopped(&run);
        }
        match run.next_action() {
            Next::Done => {
                if said.is_empty() {
                    said.push("Done, sir.".into());
                }
                return Outcome::Say(said.join(" "));
            }
            Next::Failed { spoken } => {
                said.push(spoken);
                return Outcome::Say(said.join(" "));
            }
            Next::Confirm { cap, read_back } => {
                if let Err(e) = precheck(cap).await {
                    said.push(e);
                    return Outcome::Say(said.join(" "));
                }
                let prompt = if said.is_empty() { read_back } else { format!("{} {}", said.join(" "), read_back) };
                supersede_waiting_send(&run);
                let Some(nonce) = stash(app.path().app_data_dir().ok().as_deref(), run) else {
                    said.push("I couldn't prepare a safe confirmation, sir, so I haven't done it.".into());
                    return Outcome::Say(said.join(" "));
                };
                let pending = pending_payload(cap, &nonce);
                orchestrator::emit(app, &OrchestratorEvent::Confirm { prompt: prompt.clone(), request_id: request_id.clone(), command: pending.clone() });
                let payload = serde_json::json!({ "requestId": request_id, "prompt": prompt, "command": pending });
                if let Err(e) = crate::commands::show_sidebar_with_confirmation(app.clone(), "Action Confirmation".to_string(), prompt, payload).await {
                    tracing::warn!("[FLOW] confirmation sidebar failed to open: {e}");
                }
                return Outcome::Asked;
            }
            Next::Run { cap, inputs } => {
                let result = match tokio::time::timeout(cap_timeout_for(cap), run_cap(app, cap, &inputs, &cancel)).await {
                    Ok(r) => r,
                    Err(_) => Err(timed_out_reason(cap)),
                };
                // A stop that arrived while the step ran wins over its result: nothing more is said or done.
                if cancel.load(Ordering::Relaxed) {
                    return stopped(&run);
                }
                match result {
                    Ok((out, line)) => {
                        said.extend(line);
                        run.record(out);
                    }
                    Err(e) => {
                        said.push(run.failure_line(&e));
                        return Outcome::Say(said.join(" "));
                    }
                }
            }
        }
    }
}

/// Checks made BEFORE asking the user to approve, so they are never asked to approve something that cannot run.
async fn precheck(cap: &str) -> Result<(), String> {
    if cap == "whatsapp.send" {
        use crate::mcp_client::PairingState;
        let client = crate::stt::shared_client();
        let state = tokio::time::timeout(Duration::from_secs(3), crate::mcp_client::query_pairing_status(&client)).await;
        return match state {
            Ok(PairingState::Ready) => Ok(()),
            Ok(PairingState::AwaitingQr { .. }) => Err("WhatsApp isn't linked yet, sir, so I can't send that. Scan the QR code in the Command Hub first.".into()),
            _ => Err("WhatsApp isn't reachable right now, sir, so I can't send that. Start the WhatsApp bridge and ask again.".into()),
        };
    }
    Ok(())
}

// ─── Real adapters ─────────────────────────────────────────────────────

type CapOut = (BTreeMap<String, Value>, Option<String>);

async fn fetch_full(email: Option<String>, id: String) -> Option<serde_json::Value> {
    use crate::memcore::google_io;
    google_io::with_client(email.as_deref(), move |c| {
        let id = id.clone();
        async move { google_io::gmail_full(&c, &id).await }
    })
    .await
    .ok()
}

async fn recent_ids(email: Option<&str>) -> Vec<String> {
    use crate::memcore::google_io;
    google_io::with_client(email, |c| async move { google_io::gmail_recent_ids(&c).await }).await.unwrap_or_default()
}

/// Where the text came from, for the read-back: "an email from Acme".
fn sender_label(msg: &serde_json::Value) -> String {
    let from = crate::memcore::explain::header_value(msg, "From").unwrap_or_default();
    let name = from.split('<').next().unwrap_or("").trim().trim_matches('"').trim().to_string();
    let name: String = name.chars().take(40).collect();
    if name.is_empty() {
        "an email".into()
    } else {
        format!("an email from {name}")
    }
}

/// The place in the mail just read (whichever connected account holds it), else in the newest mail of every
/// connected account: the first one that carries a Maps link or a location line. Returns (place, origin label).
async fn find_place(mail_id: &str, cancel: &Arc<AtomicBool>) -> Result<(String, String), String> {
    use crate::memcore::{explain, google_io};
    let accounts = google_io::list_accounts(google_io::can_read_mail);
    if accounts.is_empty() {
        return Err("Gmail isn't connected".into());
    }
    if !mail_id.is_empty() {
        for acc in &accounts {
            if let Some(msg) = fetch_full(acc.email.clone(), mail_id.to_string()).await {
                if let Some(p) = explain::extract_place(&msg) {
                    return Ok((p, sender_label(&msg)));
                }
                break;
            }
        }
    }
    for acc in &accounts {
        for id in recent_ids(acc.email.as_deref()).await.into_iter().filter(|m| m != mail_id).take(5) {
            // each mail is a network round trip: a stop must not wait for all of them
            if cancel.load(Ordering::Relaxed) {
                return Err("stopped".into());
            }
            if let Some(msg) = fetch_full(acc.email.clone(), id).await {
                if let Some(p) = explain::extract_place(&msg) {
                    return Ok((p, sender_label(&msg)));
                }
            }
        }
    }
    Err("I couldn't find a place or a Maps link in your latest emails".into())
}

/// Each adapter wraps an existing center function and reports provenance on what it returns.
async fn run_cap<R: Runtime>(app: &AppHandle<R>, cap: &str, inputs: &BTreeMap<String, Value>, cancel: &Arc<AtomicBool>) -> Result<CapOut, String> {
    let text = |k: &str| inputs.get(k).map(|v| v.text.clone()).unwrap_or_default();
    match cap {
        "mail.check" => {
            use crate::memcore::{briefing, google_io};
            if google_io::list_accounts(google_io::can_read_mail).is_empty() {
                return Err("Gmail isn't connected".into());
            }
            let dir = app.path().app_data_dir().map_err(|_| "I couldn't open my memory".to_string())?;
            let items = briefing::important_mail(&dir, chrono::Utc::now().timestamp());
            let mut out = BTreeMap::new();
            let Some(first) = items.first() else {
                out.insert("summary".into(), value("Nothing important".into(), Trust::Untrusted, "your email"));
                out.insert("ref".into(), value(String::new(), Trust::Derived, "your email"));
                return Ok((out, Some("Nothing important in your inbox, sir.".into())));
            };
            let line = briefing::mail_line(first);
            let id = first.key.as_deref().and_then(|k| k.strip_prefix("mail:")).unwrap_or("").to_string();
            out.insert("summary".into(), value(line.clone(), Trust::Untrusted, "your email"));
            out.insert("ref".into(), value(id, Trust::Derived, "your email"));
            let said = if items.len() == 1 {
                format!("You have one important email, sir: {line}.")
            } else {
                format!("You have {} important emails, sir. The most urgent is {line}.", items.len())
            };
            Ok((out, Some(said)))
        }
        "mail.extract_place" => {
            let (place, origin) = find_place(&text("mail"), cancel).await?;
            let mut out = BTreeMap::new();
            out.insert("place".into(), value(place, Trust::Untrusted, &origin));
            Ok((out, None))
        }
        "whatsapp.send" => {
            use crate::mcp_client::{call_tool, McpServer};
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .connect_timeout(Duration::from_secs(10))
                .build()
                .map_err(|e| format!("http client: {e}"))?;
            let token = crate::auth_vault::resolve_server_token(McpServer::WhatsApp).await;
            // The number from the contacts book, never the raw spoken name.
            let result = call_tool(
                McpServer::WhatsApp,
                "send_message",
                serde_json::json!({ "recipient": text("number"), "message": text("body") }),
                &client,
                token.as_deref(),
            )
            .await;
            if result.ok {
                Ok((BTreeMap::new(), Some("Sent, sir.".into())))
            } else if result.unconfirmed_write() {
                Err(crate::mcp_client::unconfirmed_reason(McpServer::WhatsApp))
            } else {
                Err(format!("WhatsApp did not accept it ({})", result.error.unwrap_or_else(|| "unknown error".into())))
            }
        }
        "maps.open_route" => {
            let dest = text("destination");
            let url = if dest.starts_with("https://") {
                dest
            } else {
                format!("https://www.google.com/maps/dir/?api=1&destination={}", crate::memcore::mailtriage::pct_encode(&dest))
            };
            crate::commands::open_maps_url(app, &url)?;
            Ok((BTreeMap::new(), Some("Opening directions, sir.".into())))
        }
        other => Err(format!("{other} is not available")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The store is process-global and `stash` sweeps expired entries, so these tests run one at a time.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        static GUARD: Mutex<()> = Mutex::new(());
        GUARD.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn paused() -> FlowRun {
        let flow = builtin().iter().find(|f| f.id == "mail_then_maps").cloned().unwrap();
        FlowRun::new(flow, &BTreeMap::new())
    }

    #[test]
    fn asking_for_the_yes_drops_the_stored_retry_of_that_send() {
        use crate::orchestrator::retry_hooks::{stash as stash_retry, take as take_retry, RETRY_TEST_GUARD};
        let _slot = RETRY_TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let flow = builtin().iter().find(|f| f.id == "mail_then_whatsapp").cloned().unwrap();
        let said = |k: &str, v: &str| (k.to_string(), v.to_string());
        let slots = BTreeMap::from([said("contact", "Ravi"), said("contact_number", "919876543210"), said("body", "flow retry test")]);
        let mut run = FlowRun::new(flow, &slots);
        let mail = |k: &str| (k.to_string(), Value { text: "m".into(), trust: Trust::Derived, origin: "an email".into() });
        run.record(BTreeMap::from([mail("summary"), mail("ref")]));
        assert!(matches!(run.next_action(), Next::Confirm { .. }));

        let waiting = serde_json::json!({"recipient": "919876543210", "message": "flow retry test"});
        take_retry();
        stash_retry(crate::mcp_client::McpServer::WhatsApp, "send_message", &waiting);
        supersede_waiting_send(&run);
        assert!(!take_retry(), "the stored copy must not go while this one waits for a yes");
    }

    #[test]
    fn a_confirmation_token_works_once() {
        let _g = serial();
        let nonce = stash(None, paused()).unwrap();
        assert!(matches!(take(&nonce), Taken::Ready(_, None)));
        assert!(matches!(take(&nonce), Taken::Unknown), "a second yes (card click plus spoken yes) finds nothing");
    }

    #[test]
    fn an_unknown_or_forged_token_finds_nothing() {
        let _g = serial();
        assert!(matches!(take("not-a-token"), Taken::Unknown));
        assert!(matches!(take(""), Taken::Unknown));
        let a = stash(None, paused()).unwrap();
        let b = stash(None, paused()).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
    }

    #[test]
    fn an_old_confirmation_expires_and_a_no_discards_it() {
        let _g = serial();
        let old = stash_at(None, paused(), Instant::now() - PENDING_TTL - Duration::from_secs(5)).unwrap();
        assert!(matches!(take(&old), Taken::Expired));
        assert!(matches!(take(&old), Taken::Unknown), "an expired token is gone too");
        let nonce = stash(None, paused()).unwrap();
        discard(&nonce);
        assert!(matches!(take(&nonce), Taken::Unknown));
    }

    #[test]
    fn expired_entries_are_swept_when_a_new_one_is_stashed() {
        let _g = serial();
        let old = stash_at(None, paused(), Instant::now() - PENDING_TTL - Duration::from_secs(5)).unwrap();
        let _fresh = stash(None, paused());
        assert!(!PENDING.lock().unwrap().contains_key(&old));
    }

    #[test]
    fn contacts_resolve_to_a_number_or_say_why_not() {
        let dir = std::env::temp_dir().join(format!("nexus_flow_contacts_{}", new_nonce().unwrap()));
        std::fs::create_dir_all(&dir).unwrap();
        // no book at all: asks for a number instead of guessing
        let err = resolve_contact(&dir, "ravi").unwrap_err();
        assert!(err.contains("don't have a number for ravi"), "{err}");
        std::fs::write(dir.join("contacts.json"), r#"{"Ravi Kumar":"+91 98765 43210","Ravi Teja":"+91 90000 11111","Asha":"+91 91111 22222"}"#).unwrap();
        let err = resolve_contact(&dir, "ravi").unwrap_err();
        assert!(err.contains("more than one ravi") && err.contains("Ravi Kumar") && err.contains("Ravi Teja"), "{err}");
        let (name, number) = resolve_contact(&dir, "Asha").unwrap();
        assert_eq!(name, "Asha");
        assert!(number.ends_with("9111122222"), "{number}");
        assert!(resolve_contact(&dir, "Ravi Kumar").is_ok());
        assert!(resolve_contact(&dir, "Zed").unwrap_err().contains("don't have a number for Zed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_read_back_label_names_the_sender() {
        let msg = serde_json::json!({"payload": {"headers": [{"name": "From", "value": "\"Acme Events\" <hello@acme.example>"}]}});
        assert_eq!(sender_label(&msg), "an email from Acme Events");
        assert_eq!(sender_label(&serde_json::json!({})), "an email");
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;

    static GUARD: Mutex<()> = Mutex::new(());

    /// Both test modules use the one pending map.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        GUARD.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("nexus_flow_ckpt_{}", new_nonce().unwrap()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn waiting_send() -> FlowRun {
        let flow = builtin().iter().find(|f| f.id == "mail_then_whatsapp").cloned().unwrap();
        let said = |k: &str, v: &str| (k.to_string(), v.to_string());
        let slots = BTreeMap::from([said("contact", "Ravi"), said("contact_number", "919876543210"), said("body", "see you")]);
        let mut run = FlowRun::new(flow, &slots);
        let mail = |k: &str| (k.to_string(), Value { text: "m".into(), trust: Trust::Derived, origin: "an email".into() });
        run.record(BTreeMap::from([mail("summary"), mail("ref")]));
        run
    }

    /// The process ends: memory is gone, the file stays.
    fn restart(d: &Path, nonce: &str) {
        PENDING.lock().unwrap().remove(nonce);
        OWN.lock().unwrap().remove(nonce);
        crate::memcore::forget_cached_store(d);
    }

    fn rows(d: &Path) -> usize {
        crate::memcore::with_store(d, |s| s.checkpoint_rows().len()).unwrap()
    }

    #[test]
    fn a_confirmation_comes_back_as_a_card_runs_once_and_is_only_reported_after_that() {
        let _g = serial();
        let d = dir();
        let nonce = stash(Some(&d), waiting_send()).unwrap();
        restart(&d, &nonce);
        assert!(matches!(take(&nonce), Taken::Unknown), "nothing can be taken before it is read back");
        let found = recover(&d, unix_now());
        let (token, question) = found.card.expect("a card");
        assert_eq!(token, nonce);
        assert!(question.contains("919876543210") && question.contains("see you"), "{question}");
        assert!(!found.unclear_send);
        assert!(matches!(take(&nonce), Taken::Ready(_, Some(_))));
        assert!(matches!(take(&nonce), Taken::Unknown), "a second click");
        // NEXUS dies before the send reports back
        restart(&d, &nonce);
        let found = recover(&d, unix_now());
        assert!(found.card.is_none() && found.unclear_send);
        assert!(matches!(take(&nonce), Taken::Unknown));
        assert_eq!(rows(&d), 0);
        assert!(!recover(&d, unix_now()).unclear_send, "said once");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_this_run_started_is_left_alone_by_the_start_up_recovery() {
        let _g = serial();
        let d = dir();
        let nonce = stash(Some(&d), waiting_send()).unwrap();
        let found = recover(&d, unix_now());
        assert!(found.card.is_none() && !found.unclear_send);
        assert!(matches!(take(&nonce), Taken::Ready(..)));
        // it is sending now: recovery must not report it or remove its row
        assert!(!recover(&d, unix_now()).unclear_send);
        assert_eq!(rows(&d), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_finished_or_refused_confirmation_leaves_nothing_behind() {
        let _g = serial();
        let d = dir();
        let nonce = stash(Some(&d), waiting_send()).unwrap();
        assert!(matches!(take(&nonce), Taken::Ready(..)));
        settle(&d, &nonce, false);
        assert_eq!(rows(&d), 0);
        let no = stash(Some(&d), waiting_send()).unwrap();
        discard(&no);
        restart(&d, &no);
        let found = recover(&d, unix_now());
        assert!(found.card.is_none() && !found.unclear_send);
        let unclear = stash(Some(&d), waiting_send()).unwrap();
        assert!(matches!(take(&unclear), Taken::Ready(..)));
        settle(&d, &unclear, true);
        restart(&d, &unclear);
        assert!(recover(&d, unix_now()).unclear_send);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn expired_erased_and_surplus_confirmations_do_not_run() {
        let _g = serial();
        let d = dir();
        let old = stash(Some(&d), waiting_send()).unwrap();
        restart(&d, &old);
        assert!(recover(&d, unix_now() + PENDING_TTL.as_secs() as i64 + 2).card.is_none());
        assert_eq!(rows(&d), 0);
        let erased = stash(Some(&d), waiting_send()).unwrap();
        crate::memcore::wipe(&d);
        assert!(matches!(take(&erased), Taken::Unknown), "forget everything also forgets what was waiting");
        let _ = std::fs::remove_dir_all(&d);
        // a fresh folder: in tests a wipe keeps its new key in memory only, so it cannot be reopened
        let d = dir();
        let first = stash(Some(&d), waiting_send()).unwrap();
        let second = stash(Some(&d), waiting_send()).unwrap();
        restart(&d, &first);
        restart(&d, &second);
        let (shown, _) = recover(&d, unix_now() + 1).card.expect("one card");
        assert_eq!(rows(&d), 1, "only the one on screen is kept");
        assert!(shown == first || shown == second);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_yes_that_cannot_be_recorded_does_nothing_and_can_be_repeated() {
        let _g = serial();
        let d = dir();
        let nonce = stash(Some(&d), waiting_send()).unwrap();
        let file = crate::memory::resolve_memory_dir(&d).join("memcore.enc");
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(file.join("in_the_way")).unwrap();
        assert!(matches!(take(&nonce), Taken::NotSafe));
        std::fs::remove_dir_all(&file).unwrap();
        std::fs::write(&file, bytes).unwrap();
        assert!(matches!(take(&nonce), Taken::Ready(..)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn with_memory_switched_off_a_confirmation_stays_in_memory() {
        let _g = serial();
        let d = dir();
        std::fs::write(d.join("settings.json"), r#"{"memcore": false}"#).unwrap();
        let nonce = stash(Some(&d), waiting_send()).unwrap();
        assert!(!crate::memory::resolve_memory_dir(&d).join("memcore.enc").exists());
        assert!(matches!(take(&nonce), Taken::Ready(_, None)));
        assert!(matches!(take(&nonce), Taken::Unknown));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_restored_card_is_silent_and_the_start_up_calls_it() {
        let src = include_str!("live.rs").split("#[cfg(test)]").next().unwrap();
        let body = src.split("pub(crate) fn restore_after_start").nth(1).unwrap().split("// ─── Entry points").next().unwrap();
        assert!(body.contains("show_sidebar_with_confirmation"));
        for aloud in ["OrchestratorEvent::Confirm", "speak_prompt", "say_and_finish", "run_cap", "drive("] {
            assert!(!body.contains(aloud), "{aloud}");
        }
        assert!(include_str!("../lib.rs").contains("flows::live::restore_after_start(app.handle().clone());"));
        let resume = src.split("pub(crate) async fn resume").nth(1).unwrap().split("fn cap_timeout_for").next().unwrap();
        let (take_at, check_at, drive_at) = (resume.find("take(nonce)").unwrap(), resume.find("precheck(cap)").unwrap(), resume.find("drive(app").unwrap());
        assert!(take_at < check_at && check_at < drive_at && drive_at < resume.find("settle(dir, nonce, unclear)").unwrap());
    }
}

#[cfg(test)]
mod send_limit_tests {
    #[test]
    fn a_send_that_outlasts_its_step_is_unconfirmed_not_failed() {
        assert!(super::cap_timeout_for("whatsapp.send") > std::time::Duration::from_secs(30), "the request reports first");
        assert!(super::timed_out_reason("whatsapp.send").contains("check WhatsApp"));
        assert_eq!(super::timed_out_reason("mail.check"), "mail.check timed out");
    }
}
