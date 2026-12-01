//! On-demand process-tree RAM sampler for NEXUS.
//!
//! No background polling: it runs only when an unload milestone (`ram_probe::log_now`) prints a `[RAM]` line.
//!
//! Working sets count shared pages once in every process that maps them, so the total is an upper bound. Commit is
//! reported for NEXUS itself only (0 = it could not be read).

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct RamSnapshot {
    pub nexus_ws_mb: f64,
    pub nexus_commit_mb: f64,
    pub webview2_ws_mb: f64,
    pub webview2_procs: usize,
    pub sidecar_ws_mb: f64,
    pub sidecar_procs: usize,
    pub total_ws_mb: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct ProcEntry {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub ws_bytes: u64,
}

fn round1(bytes: u64) -> f64 {
    ((bytes as f64 / 1_048_576.0) * 10.0).round() / 10.0
}

/// Pure process-tree memory aggregation over `self_pid` and all descendants.
pub(crate) fn summarize_tree(self_pid: u32, commit_bytes: u64, procs: &[ProcEntry]) -> RamSnapshot {
    let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut self_ws = 0u64;
    for (idx, p) in procs.iter().enumerate() {
        if p.pid == self_pid {
            self_ws = p.ws_bytes;
        }
        if let Some(ppid) = p.parent_pid {
            children.entry(ppid).or_default().push(idx);
        }
    }

    let mut visited = HashSet::new();
    visited.insert(self_pid);
    let mut stack = vec![self_pid];
    let mut webview2_bytes = 0u64;
    let mut webview2_procs = 0usize;
    let mut sidecar_bytes = 0u64;
    let mut sidecar_procs = 0usize;
    let mut other_bytes = 0u64;

    while let Some(pid) = stack.pop() {
        let Some(list) = children.get(&pid) else { continue };
        for &idx in list {
            let p = &procs[idx];
            if !visited.insert(p.pid) {
                continue;
            }
            stack.push(p.pid);
            let lower = p.name.to_ascii_lowercase();
            if lower.contains("msedgewebview2") {
                webview2_bytes = webview2_bytes.saturating_add(p.ws_bytes);
                webview2_procs += 1;
            } else if lower.contains("python") || lower.contains("node") {
                sidecar_bytes = sidecar_bytes.saturating_add(p.ws_bytes);
                sidecar_procs += 1;
            } else {
                other_bytes = other_bytes.saturating_add(p.ws_bytes);
            }
        }
    }

    let total_bytes = self_ws
        .saturating_add(webview2_bytes)
        .saturating_add(sidecar_bytes)
        .saturating_add(other_bytes);

    RamSnapshot {
        nexus_ws_mb: round1(self_ws),
        nexus_commit_mb: round1(commit_bytes),
        webview2_ws_mb: round1(webview2_bytes),
        webview2_procs,
        sidecar_ws_mb: round1(sidecar_bytes),
        sidecar_procs,
        total_ws_mb: round1(total_bytes),
    }
}

#[cfg(target_os = "windows")]
fn current_commit_bytes() -> u64 {
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
        .as_bool()
    };
    if ok {
        pmc.PrivateUsage as u64
    } else {
        0
    }
}

#[cfg(not(target_os = "windows"))]
fn current_commit_bytes() -> u64 {
    0
}

/// Sample the current `nexus.exe` process tree RAM synchronously.
pub fn sample_now() -> RamSnapshot {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::new().with_memory(),
    );
    let self_pid = std::process::id();
    let entries: Vec<ProcEntry> = sys
        .processes()
        .values()
        .map(|p| ProcEntry {
            pid: p.pid().as_u32(),
            parent_pid: p.parent().map(|pp| pp.as_u32()),
            name: p.name().to_string_lossy().to_string(),
            ws_bytes: p.memory(),
        })
        .collect();
    summarize_tree(self_pid, current_commit_bytes(), &entries)
}

/// Format a compact single-line `[RAM]` log entry. Pure.
pub fn format_ram_line(tag: &str, snap: &RamSnapshot) -> String {
    format!(
        "[RAM] ({tag}) nexus_ws={:.1}MB nexus_commit={:.1}MB webview2_ws={:.1}MB({}) sidecar_ws={:.1}MB({}) total_ws_upper_bound={:.1}MB",
        snap.nexus_ws_mb,
        snap.nexus_commit_mb,
        snap.webview2_ws_mb,
        snap.webview2_procs,
        snap.sidecar_ws_mb,
        snap.sidecar_procs,
        snap.total_ws_mb
    )
}

/// Sample and log `[RAM]` on a one-shot background thread (never blocks callers).
pub fn log_now(tag: &'static str) {
    let _ = std::thread::Builder::new()
        .name("ram-probe".into())
        .spawn(move || {
            let snap = sample_now();
            tracing::info!("{}", format_ram_line(tag, &snap));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_tree_aggregates_descendants_and_ignores_unrelated_processes() {
        let mb = |n: u64| n * 1_048_576;
        let procs = vec![
            ProcEntry { pid: 100, parent_pid: Some(1), name: "nexus.exe".into(), ws_bytes: mb(90) },
            ProcEntry { pid: 200, parent_pid: Some(100), name: "msedgewebview2.exe".into(), ws_bytes: mb(50) },
            ProcEntry { pid: 201, parent_pid: Some(200), name: "msedgewebview2.exe".into(), ws_bytes: mb(80) },
            ProcEntry { pid: 300, parent_pid: Some(100), name: "python.exe".into(), ws_bytes: mb(130) },
            ProcEntry { pid: 400, parent_pid: Some(1), name: "msedgewebview2.exe".into(), ws_bytes: mb(999) }, // SearchHost, not ours
        ];
        let snap = summarize_tree(100, mb(70), &procs);
        assert_eq!(snap.nexus_ws_mb, 90.0);
        assert_eq!(snap.nexus_commit_mb, 70.0);
        assert_eq!(snap.webview2_procs, 2);
        assert_eq!(snap.webview2_ws_mb, 130.0);
        assert_eq!(snap.sidecar_procs, 1);
        assert_eq!(snap.sidecar_ws_mb, 130.0);
        assert_eq!(snap.total_ws_mb, 350.0);
        assert!(format_ram_line("idle", &snap).contains("total_ws_upper_bound=350.0MB"));
        assert_eq!(summarize_tree(100, 0, &procs).nexus_commit_mb, 0.0, "an unread commit is not shown as the working set");
    }
}
