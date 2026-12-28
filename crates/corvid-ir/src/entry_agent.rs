//! The agent a program starts with, under `corvid run` and in a built
//! program alike, and the one sentence each says when there is none.
//!
//! The interpreter, native code and the build all ask here, so they pick
//! the same agent and refuse a program with none in the same words.

use crate::{IrAgent, IrFile};
use std::path::Path;

/// The command that wants an agent to start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartedBy {
    /// `corvid run`, on the interpreter or in native code.
    Run,
    /// A plain `corvid build`, whose program starts with that agent.
    Build,
}

impl IrFile {
    /// The agent a program starts with: the one named `main` in its own
    /// file, or else its only agent. Only agents count, as
    /// [`own_agent_names`](Self::own_agent_names) counts them: a calc, an
    /// action, an imported module's agent and the compiler's route agents
    /// are not agents to the person who wrote the program, so none of
    /// them makes a second agent, and none is started for being alone.
    pub fn entry_agent(&self) -> Option<&IrAgent> {
        if let Some(main) = self.agents.iter().find(|agent| agent.name == "main" && !self.agent_sources.contains_key(&agent.name)) {
            return Some(main);
        }
        let mut own = self.own_agents();
        match (own.next(), own.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }

    /// What `by` says when the program has no agent to start with, or
    /// `None` when it has one. A program a server serves is given the line
    /// that serves or builds it, with `source`'s path when it is known; any
    /// other is told to name one of its agents `main`. Only agents are
    /// listed (`own_agent_names`): never a calc, an action or an imported
    /// module's agent.
    pub fn no_entry_agent_sentence(&self, source: Option<&Path>, by: StartedBy) -> Option<String> {
        if self.entry_agent().is_some() {
            return None;
        }
        let own = self.own_agent_names();
        let file = source.map(|path| format!(" {}", path.display())).unwrap_or_default();
        let serves = if self.servers.iter().any(|server| !server.routes.is_empty()) {
            Some("declares a server")
        } else if !self.actions.is_empty() {
            Some("declares actions, which a server serves")
        } else {
            None
        };
        if let Some(serves) = serves {
            let agents = if own.is_empty() { String::new() } else { format!(" Its agents: {}", own.join(", ")) };
            let (line, starts) = match by {
                StartedBy::Run => (format!("Serve it with:\n    corvid serve{file}"), "`corvid run` starts with an agent named `main`"),
                StartedBy::Build => (
                    format!("Build the server with:\n    corvid build{file} --target server"),
                    "A plain `corvid build` makes a program that starts with an agent named `main`",
                ),
            };
            return Some(format!("this program {serves}. {line}\n{starts}, and this program has none.{agents}"));
        }
        let starter = match by {
            StartedBy::Run => "`corvid run`",
            StartedBy::Build => "a built program",
        };
        Some(if own.is_empty() {
            format!("this program has no agent of its own for {starter} to start with; write an agent named `main`")
        } else {
            format!(
                "this program has several agents and none is named `main`, so {starter} has no agent to start with. Name one of them `main`. Its agents: {}",
                own.join(", ")
            )
        })
    }
}
