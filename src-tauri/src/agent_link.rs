//! What the user sees for each coding agent NEXUS found on this laptop: connected or not, and whether it has actually
//! reported yet. `agent_autohook` installs the hooks by itself; this module answers "did it work?" without a guess.
//!
//! Pure over its inputs (which agents are present, which have a hook, which have reported an event), so it is tested
//! without touching the user's files. A hook that is written but never fires is shown as "waiting", never as working.
use crate::agent_hooks::{Agent, ALL_AGENTS};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// The hook is installed and the agent has reported at least one event since NEXUS started.
    Reporting,
    /// The hook is installed; the agent has not reported yet (it must be restarted or used once).
    WaitingForFirstEvent,
    /// The agent is here but has no NEXUS hook (auto-connect is off, or it failed).
    NotConnected,
    /// No hook mechanism exists for it (Trae): only its processes and window can be watched.
    ObserveOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub name: &'static str,
    pub label: &'static str,
    pub link: Link,
    /// One plain sentence for the user.
    pub note: String,
}

/// Pure: the state of one present agent.
pub fn link_state(agent: Agent, hook_installed: bool, reported: bool) -> Link {
    if agent.observe_only() {
        return Link::ObserveOnly;
    }
    match (hook_installed, reported) {
        // an event proves the path works even when the file check cannot see the hook (Devin shares Claude's)
        (_, true) => Link::Reporting,
        (true, false) => Link::WaitingForFirstEvent,
        (false, false) => Link::NotConnected,
    }
}

fn note(agent: Agent, link: Link) -> String {
    match link {
        Link::Reporting => "Connected and reporting.".into(),
        Link::WaitingForFirstEvent => format!("Connected. {} Nothing has been reported yet.", agent.restart_note()),
        Link::NotConnected => "Found, but not connected. Press Connect now, or say \"hook up all agents\".".into(),
        Link::ObserveOnly => format!("{} NEXUS watches its window and processes instead.", agent.restart_note()),
    }
}

/// Pure: one row per present agent, in `ALL_AGENTS` order. Agents that are not on this laptop are left out.
pub fn rows(present: &[Agent], hook_installed: impl Fn(Agent) -> bool, reported: impl Fn(Agent) -> bool) -> Vec<Row> {
    ALL_AGENTS
        .iter()
        .copied()
        .filter(|a| present.contains(a))
        .map(|a| {
            let link = link_state(a, hook_installed(a), reported(a));
            Row { name: a.name(), label: a.label(), link, note: note(a, link) }
        })
        .collect()
}

/// Pure: the sentence spoken once after the first scan, so a new user knows what was set up and what is left to do.
pub fn first_run_summary(rows: &[Row]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let names = |l: Link| rows.iter().filter(|r| r.link == l).map(|r| r.label).collect::<Vec<_>>();
    let join = |v: Vec<&str>| match v.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [a, b] => format!("{a} and {b}"),
        many => format!("{} and {}", many[..many.len() - 1].join(", "), many[many.len() - 1]),
    };
    let ok = names(Link::Reporting);
    let wait = names(Link::WaitingForFirstEvent);
    let bad = names(Link::NotConnected);
    let mut parts = Vec::new();
    if !ok.is_empty() {
        parts.push(format!("{} {} reporting", join(ok.clone()), if ok.len() == 1 { "is" } else { "are" }));
    }
    if !wait.is_empty() {
        parts.push(format!("{} {} connected, restart {} once", join(wait.clone()), if wait.len() == 1 { "is" } else { "are" }, if wait.len() == 1 { "it" } else { "them" }));
    }
    if !bad.is_empty() {
        parts.push(format!("{} could not be connected", join(bad)));
    }
    if parts.is_empty() {
        return None;
    }
    Some(format!("Agent check done, sir: {}.", parts.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_that_never_fired_is_waiting_not_working() {
        assert_eq!(link_state(Agent::Claude, true, false), Link::WaitingForFirstEvent);
        assert_eq!(link_state(Agent::Claude, true, true), Link::Reporting);
        assert_eq!(link_state(Agent::Claude, false, false), Link::NotConnected);
    }

    #[test]
    fn an_event_proves_the_path_even_without_a_visible_hook() {
        assert_eq!(link_state(Agent::Devin, false, true), Link::Reporting);
    }

    #[test]
    fn trae_is_always_observe_only() {
        assert_eq!(link_state(Agent::Trae, false, false), Link::ObserveOnly);
        assert_eq!(link_state(Agent::Trae, true, true), Link::ObserveOnly);
    }

    #[test]
    fn only_agents_on_this_laptop_get_a_row_in_a_stable_order() {
        let r = rows(&[Agent::OpenCode, Agent::Claude, Agent::Antigravity], |a| a != Agent::OpenCode, |a| a == Agent::Claude);
        let names: Vec<&str> = r.iter().map(|x| x.name).collect();
        assert_eq!(names, ["claude", "antigravity", "opencode"]);
        assert_eq!(r[0].link, Link::Reporting);
        assert_eq!(r[1].link, Link::WaitingForFirstEvent);
        assert_eq!(r[2].link, Link::NotConnected);
        assert!(rows(&[], |_| true, |_| true).is_empty());
    }

    #[test]
    fn the_first_run_line_names_every_agent_once_and_says_what_is_left() {
        let r = rows(&[Agent::Claude, Agent::Antigravity, Agent::OpenCode], |a| a != Agent::OpenCode, |a| a == Agent::Claude);
        let s = first_run_summary(&r).unwrap();
        assert!(s.contains("Claude Code is reporting"), "{s}");
        assert!(s.contains("Antigravity is connected, restart it once"), "{s}");
        assert!(s.contains("OpenCode could not be connected"), "{s}");
        for l in ["Claude Code", "Antigravity", "OpenCode"] {
            assert_eq!(s.matches(l).count(), 1, "{l} in {s}");
        }
    }

    #[test]
    fn plural_wording_and_silence_when_nothing_is_found() {
        let r = rows(&[Agent::Claude, Agent::Codex], |_| true, |_| false);
        assert!(first_run_summary(&r).unwrap().contains("Claude Code and Codex are connected, restart them once"));
        assert!(first_run_summary(&[]).is_none());
    }

    #[test]
    fn every_note_is_one_short_sentence_group_without_internal_ids() {
        for a in ALL_AGENTS {
            for l in [Link::Reporting, Link::WaitingForFirstEvent, Link::NotConnected, Link::ObserveOnly] {
                let n = note(a, l);
                assert!(!n.is_empty() && n.len() < 260 && !n.contains("session_") && !n.contains("::"), "{n}");
            }
        }
    }
}
