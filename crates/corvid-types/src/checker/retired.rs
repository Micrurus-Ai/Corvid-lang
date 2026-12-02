//! Calls to a retired declaration (retired declarations RD-1).
//!
//! `@retired("…")` on a tool, prompt, agent or action keeps it working and
//! makes each call a warning, `W0210`, naming it and the reason, so the
//! program learns where to change and to what. A call from a declaration
//! that is itself retired is not warned, so a library can retire a family
//! of declarations at once.

use super::Checker;
use crate::errors::{TypeWarning, TypeWarningKind};
use corvid_ast::{Decl, Retirement, Span};

/// The retirement a declaration carries, when it is one that can be called.
pub(super) fn retirement(decl: &Decl) -> Option<&Retirement> {
    match decl {
        Decl::Tool(tool) => tool.retired.as_ref(),
        Decl::Prompt(prompt) => prompt.retired.as_ref(),
        Decl::Agent(agent) => agent.retired.as_ref(),
        _ => None,
    }
}

impl<'a> Checker<'a> {
    /// Warn at `span` when the called `decl` is retired.
    pub(super) fn warn_if_retired(&mut self, name: &str, decl: Option<&Decl>, span: Span) {
        if self.inside_retired {
            return;
        }
        if let Some(retired) = decl.and_then(retirement) {
            self.warnings.push(TypeWarning::new(TypeWarningKind::RetiredCall { name: name.to_string(), reason: retired.reason.clone() }, span));
        }
    }

    /// The declaration in this file that `entry` names.
    pub(super) fn local_decl(&self, entry_span: Span) -> Option<&'a Decl> {
        self.file.decls.iter().find(|decl| match decl {
            Decl::Tool(tool) => tool.name.span == entry_span || tool.span == entry_span,
            Decl::Prompt(prompt) => prompt.name.span == entry_span || prompt.span == entry_span,
            Decl::Agent(agent) => agent.name.span == entry_span || agent.span == entry_span,
            _ => false,
        })
    }
}
