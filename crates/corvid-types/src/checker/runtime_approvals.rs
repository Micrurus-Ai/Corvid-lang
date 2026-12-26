//! The approvals the runtime asks for itself at a call, with no `approve`
//! written in the source
//! (`docs/proposals/an-untrusted-mcp-call-is-an-approval-step.md`):
//!
//! - a call to an MCP server that `corvid.toml` declares and does not mark
//!   `trust = "autonomous"`: the runtime asks a person before each call;
//! - a call to a tool whose effect is `trust: autonomous_if_confident(T)`:
//!   the runtime asks a person when the model was less sure than `T`.
//!
//! Each is an approval step of the entry point that reaches it, as an
//! `approve` is: it lets the entry point declare `@approval(...)`, and it
//! counts toward the steps `reviewers:` speaks for.
//!
//! A store write under `policy approval_required: true` also asks, but no
//! Corvid source reaches one today (only a host embedding a built library
//! does, through its catalog), so there is nothing here to count yet.

use super::Checker;
use corvid_ast::{Expr, File, Literal};
use corvid_resolve::{Binding, DeclKind, Resolved, ResolvedModule};

/// An approval the runtime asks for at one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AskedByRuntime {
    /// A call to an MCP server that is not `trust = "autonomous"`. `server`
    /// is `None` when the source names it at run time and `corvid.toml`
    /// declares at least one server it does not trust: the call may reach
    /// one, so it may ask. `tool` is `None` when the source does not name
    /// it with a literal.
    UntrustedMcp { server: Option<String>, tool: Option<String> },
    /// A call to a tool gated on how sure a model was of its arguments.
    ConfidenceGate { tool: String },
}

impl AskedByRuntime {
    /// What a reviewer is shown for this step: the runtime's own label.
    pub(super) fn label(&self) -> String {
        match self {
            Self::UntrustedMcp { server, tool } => {
                crate::config::mcp_approval_label(server.as_deref().unwrap_or("..."), tool.as_deref().unwrap_or("..."))
            }
            Self::ConfidenceGate { tool } => crate::config::confidence_gate_approval_label(tool),
        }
    }
}

/// Where a call is written: the file being checked, or a module it imports.
#[derive(Clone, Copy)]
pub(super) enum Place<'m> {
    Root,
    Module(&'m ResolvedModule),
}

impl<'a> Checker<'a> {
    /// The file a call in `place` is written in, and its resolution.
    pub(super) fn place_source(&self, place: Place<'a>) -> (&'a File, &'a Resolved) {
        match place {
            Place::Root => (self.file, self.resolved),
            Place::Module(module) => (module.file.as_ref(), module.resolved.as_ref()),
        }
    }

    /// The imports a call in `place` can reach a module through.
    pub(super) fn place_imports(&self, place: Place<'a>) -> Option<crate::effects::CostImports<'a>> {
        let root = self.root_imports?;
        Some(match place {
            Place::Root => crate::effects::CostImports { all_modules: root.all_modules, here: root.here.clone(), config: root.config },
            Place::Module(module) => {
                crate::effects::CostImports { all_modules: root.all_modules, here: module.imports.clone(), config: root.config }
            }
        })
    }

    /// The approval the runtime asks for at a call of `callee` with `args`
    /// written in `place`, if it asks one.
    pub(super) fn asked_by_runtime(&self, callee: &Expr, args: &[Expr], place: Place<'a>) -> Option<AskedByRuntime> {
        if self.calls_mcp(callee, place) {
            return self.untrusted_mcp_call(args);
        }
        let (file, resolved) = self.place_source(place);
        if let Expr::Ident { name, .. } = callee {
            let declared = match resolved.bindings.get(&name.span) {
                Some(Binding::Decl(id)) => Some(resolved.symbols.get(*id)),
                _ => None,
            };
            if declared.is_some_and(|entry| entry.kind == DeclKind::Tool) {
                let registry = match place {
                    Place::Root => Some(self.registry),
                    Place::Module(module) => self.module_registries.and_then(|registries| registries.get(&module.path)),
                };
                return registry.and_then(|registry| confidence_gated(file, &name.name, registry));
            }
        }
        // A tool of another module, called by its `use` name or `alias.name`.
        let imports = self.place_imports(place)?;
        let (module, name, kind) = crate::effects::imported_callee(callee, file, resolved, &imports)?;
        if kind != DeclKind::Tool {
            return None;
        }
        let registry = self.module_registries.and_then(|registries| registries.get(&module.path))?;
        confidence_gated(module.file.as_ref(), &name, registry)
    }

    /// Whether a call of `callee` written in `place` is a call of
    /// `std:mcp`'s `mcp_call`: by its own name, by its `use` name, or as
    /// `alias.mcp_call`. The one test of it, for the approval a call asks
    /// for and for the check that its server is declared.
    pub(super) fn calls_mcp(&self, callee: &Expr, place: Place<'a>) -> bool {
        let (file, resolved) = self.place_source(place);
        if let Expr::Ident { name, .. } = callee {
            let declared = match resolved.bindings.get(&name.span) {
                Some(Binding::Decl(id)) => Some(resolved.symbols.get(*id)),
                _ => None,
            };
            let is_tool = declared.is_some_and(|entry| matches!(entry.kind, DeclKind::Tool | DeclKind::ImportedUse));
            if is_tool && name.name == crate::config::MCP_CALL_TOOL {
                return true;
            }
            if declared.is_some_and(|entry| entry.kind == DeclKind::Tool) {
                return false;
            }
        }
        self.place_imports(place)
            .and_then(|imports| crate::effects::imported_callee(callee, file, resolved, &imports))
            .is_some_and(|(_, name, kind)| kind == DeclKind::Tool && name == crate::config::MCP_CALL_TOOL)
    }

    /// The approval a call to `mcp_call` with `args` asks for: when its
    /// server, written as a literal, is one `corvid.toml` declares and does
    /// not trust; or, when the server is named at run time, whenever
    /// `corvid.toml` declares any server it does not trust. Which server a
    /// run-time name picks cannot be known here, and assuming it picks a
    /// trusted one would be trust nobody declared, so the call counts as
    /// one that may ask. With every declared server trusted, or none
    /// declared, it cannot ask.
    fn untrusted_mcp_call(&self, args: &[Expr]) -> Option<AskedByRuntime> {
        let mcp = self.mcp?;
        let server = match string_literal(args.first()?) {
            Some(server) if mcp.asks_approval(&server) => Some(server),
            Some(_) => return None,
            None if mcp.untrusted_servers().is_empty() => return None,
            None => None,
        };
        let tool = args.get(1).and_then(string_literal);
        Some(AskedByRuntime::UntrustedMcp { server, tool })
    }
}

/// The confidence gate on the tool `name` of `file`, read in `registry`.
fn confidence_gated(file: &File, name: &str, registry: &crate::effects::EffectRegistry) -> Option<AskedByRuntime> {
    let tool = crate::effects::find_tool(file, name)?;
    let effects: Vec<String> = tool.effect_row.effects.iter().map(|effect| effect.name.name.clone()).collect();
    crate::effects::confidence_gated_effect(registry, &effects)?;
    Some(AskedByRuntime::ConfidenceGate { tool: name.to_string() })
}

pub(super) fn string_literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Literal { value: Literal::String(text), .. } => Some(text.clone()),
        _ => None,
    }
}
