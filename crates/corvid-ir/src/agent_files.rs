//! The file each agent is written in: the program's root file, or the
//! imported module [`IrFile::agent_modules`] records for it.
//!
//! An agent is asked for by its id. Two agents in two files may share a
//! name, so a name alone does not say which file: the root file's
//! `nightly` was once taken for an imported module's `nightly`, and its
//! run errors were shown at a line of the module (readiness item 623).

use std::path::Path;

use corvid_resolve::DefId;

use crate::IrFile;

/// The file the agents of one name are written in
/// ([`IrFile::file_of_agents_named`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentFile<'a> {
    /// The program's root file.
    Root,
    /// One imported module, by the path the module resolution keeps.
    Module(&'a Path),
    /// More than one file declares an agent of the name, so the name does
    /// not say which.
    Shared,
}

impl IrFile {
    /// The imported module `agent` is written in, or `None` for an agent
    /// of the root file.
    pub fn agent_module(&self, agent: DefId) -> Option<&Path> {
        self.agent_modules.get(&agent).map(|path| path.as_path())
    }

    /// The file the agents named `name` are written in, for a caller that
    /// holds only a name. A caller that holds the agent asks
    /// [`agent_module`](Self::agent_module). A name no agent has is the
    /// root file's, where a span with no agent is read.
    pub fn file_of_agents_named(&self, name: &str) -> AgentFile<'_> {
        let mut files = self.agents.iter().filter(|agent| agent.name == name).map(|agent| self.agent_module(agent.id));
        let Some(first) = files.next() else {
            return AgentFile::Root;
        };
        if files.any(|file| file != first) {
            return AgentFile::Shared;
        }
        match first {
            Some(module) => AgentFile::Module(module),
            None => AgentFile::Root,
        }
    }

    /// Where `span` is in the file of `agent`, as a person reads it
    /// ([`corvid_ast::place_lines`]): an agent from an imported module is
    /// shown in that module, and any other in the root file. `None` when
    /// the program has no sources or the span names nothing in them.
    pub fn place_of(&self, agent: Option<DefId>, span: corvid_ast::Span) -> Option<String> {
        self.sources.as_ref()?.place_of(agent.and_then(|agent| self.agent_module(agent)), span)
    }
}
