//! A use of a grounded value that native code does not build yet, with
//! where it is written: the words a build error shows, the span, and the
//! declaration or agent that holds it. A span counts from the start of its
//! own file, so the holder is what tells a program of several files which
//! file the span is in (docs/launch/market-readiness.md, item 298).

use corvid_ast::Span;
use corvid_resolve::DefId;

/// A refused use and where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundedUse {
    /// What was found, in words a build error can show.
    pub found: String,
    /// Where it is written, in the file of [`GroundedUse::written_in`].
    pub span: Span,
    /// The declaration or agent whose text holds the span.
    pub written_in: WrittenIn,
}

/// The declaration or agent a refused use is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenIn {
    /// A type, tool or prompt declaration, by name.
    Declaration(String),
    /// An agent, by id: its signature or its body. Two files may each
    /// declare an agent of one name, so the id is what says which file.
    Agent(DefId),
}

impl GroundedUse {
    pub(crate) fn in_declaration(found: String, span: Span, name: &str) -> Self {
        Self { found, span, written_in: WrittenIn::Declaration(name.to_string()) }
    }

    pub(crate) fn in_agent(found: String, span: Span, agent: DefId) -> Self {
        Self { found, span, written_in: WrittenIn::Agent(agent) }
    }
}
