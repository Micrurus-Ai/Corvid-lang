//! Following a call written as a method, `value.name(...)`, to the tool,
//! prompt or agent it reaches.
//!
//! Which declaration that is depends on the receiver's type, so only the
//! checker can tell. It records its answer in [`MethodCalls`] as it checks
//! the call, and the effect, cost and approval analyses read that record:
//! the call is resolved once, by the checker, and never a second way here.

use corvid_ast::{AgentDecl, Decl, Expr, ExtendMethodKind, File, PromptDecl, Span, ToolDecl};
use corvid_resolve::{DefId, Resolved};
use std::collections::HashMap;

/// The declared method each `value.name(...)` call reaches, keyed by the
/// span of `name` where the call writes it.
pub type MethodCalls = HashMap<Span, DefId>;

/// What the method calls written in an imported `module` reach: its own
/// type check's record. The checker records it for every module before an
/// analysis follows a call into one (`checker/imported_methods.rs`); a
/// module graph built and analysed without the checker has none, and its
/// methods are not followed.
pub(crate) fn module_method_calls(module: &corvid_resolve::ResolvedModule) -> &MethodCalls {
    static NONE: std::sync::OnceLock<MethodCalls> = std::sync::OnceLock::new();
    module.method_calls.as_deref().unwrap_or_else(|| NONE.get_or_init(MethodCalls::new))
}

/// A declared method, with the type it was declared on.
pub(crate) struct MethodDecl<'a> {
    pub type_name: &'a str,
    pub kind: &'a ExtendMethodKind,
}

impl<'a> MethodDecl<'a> {
    /// The name the analyses show for it: `Account.drain`.
    pub fn label(&self) -> String {
        let name = match self.kind {
            ExtendMethodKind::Tool(tool) => &tool.name.name,
            ExtendMethodKind::Prompt(prompt) => &prompt.name.name,
            ExtendMethodKind::Agent(agent) => &agent.name.name,
        };
        format!("{}.{name}", self.type_name)
    }

    pub fn tool(&self) -> Option<&'a ToolDecl> {
        match self.kind {
            ExtendMethodKind::Tool(tool) => Some(tool),
            _ => None,
        }
    }

    pub fn prompt(&self) -> Option<&'a PromptDecl> {
        match self.kind {
            ExtendMethodKind::Prompt(prompt) => Some(prompt),
            _ => None,
        }
    }

    pub fn agent(&self) -> Option<&'a AgentDecl> {
        match self.kind {
            ExtendMethodKind::Agent(agent) => Some(agent),
            _ => None,
        }
    }
}

/// The method a call of `callee` reaches, when the checker resolved it as
/// a call of a declared method.
pub(crate) fn method_call_target(callee: &Expr, method_calls: &MethodCalls) -> Option<DefId> {
    let Expr::FieldAccess { field, .. } = callee else { return None };
    method_calls.get(&field.span).copied()
}

/// The declaration of the method `def_id` in `file`, found where the
/// resolver recorded it.
pub(crate) fn method_decl<'a>(file: &'a File, resolved: &Resolved, def_id: DefId) -> Option<MethodDecl<'a>> {
    let span = resolved.symbols.get(def_id).span;
    file.decls.iter().find_map(|decl| match decl {
        Decl::Extend(ext) => ext
            .methods
            .iter()
            .find(|method| method.span() == span)
            .map(|method| MethodDecl { type_name: ext.type_name.name.as_str(), kind: &method.kind }),
        _ => None,
    })
}

/// The agent `def_id` names in `file`, declared at the top level or as a
/// method, with the name the analyses show for it (`Type.method` for a
/// method). One lookup for the root file and an imported module alike.
pub(crate) fn agent_decl<'a>(file: &'a File, resolved: &Resolved, def_id: DefId) -> Option<(&'a AgentDecl, String)> {
    match method_decl(file, resolved, def_id) {
        Some(method) => method.agent().map(|agent| (agent, method.label())),
        None => {
            let name = &resolved.symbols.get(def_id).name;
            super::analyze::find_agent(file, name).map(|agent| (agent, name.clone()))
        }
    }
}

/// Every agent declared as a method in `file`, by the `DefId` the resolver
/// gave it.
pub(crate) fn method_agents<'a>(file: &'a File, resolved: &Resolved) -> Vec<(DefId, &'a AgentDecl)> {
    let mut agents = Vec::new();
    for decl in &file.decls {
        let Decl::Extend(ext) = decl else { continue };
        let Some(type_id) = resolved.symbols.lookup_def(&ext.type_name.name) else { continue };
        let Some(table) = resolved.methods.get(&type_id) else { continue };
        for method in &ext.methods {
            let ExtendMethodKind::Agent(agent) = &method.kind else { continue };
            if let Some(entry) = table.get(&method.name().name) {
                agents.push((entry.def_id, agent));
            }
        }
    }
    agents
}
