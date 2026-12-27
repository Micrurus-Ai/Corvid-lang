//! A schedule's target is checked as the call each of its runs makes.
//!
//! `schedule "0 2 * * *" zone "UTC" -> nightly(7)` runs `nightly(7)` as a
//! job. The checker reads it as that call written in code
//! (`ScheduleDecl::target_call`), so the target is found where a call's
//! callee is found, in this file or in the module a `use` name brings it
//! from, and its arguments are checked against the agent's parameters.
//! The checked call records an imported target where any imported call
//! records it (`Checked::imported_calls`), and every later reader of the
//! schedule (the contract, `corvid schedule run`) asks
//! [`crate::scheduled_agent`] for what was bound there, never the name.
//!
//! A target that names nothing is refused by the resolver, as any unknown
//! name is. One that names something other than an agent is `E0284`: each
//! run is a job, and a job runs an agent.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{Decl, File};
use corvid_resolve::{Binding, DeclKind};

impl<'a> Checker<'a> {
    pub(super) fn check_schedule_targets(&mut self, file: &File) {
        for decl in &file.decls {
            let Decl::Schedule(schedule) = decl else { continue };
            let what = match self.bindings.get(&schedule.target.span).cloned() {
                // Declared nowhere: the resolver has said so.
                None => continue,
                Some(Binding::Decl(id)) => match self.symbols.get(id).kind {
                    DeclKind::Agent => None,
                    DeclKind::ImportedUse => self
                        .module_resolution
                        .and_then(|modules| modules.lookup_imported_use(&schedule.target.name))
                        .and_then(|used| (used.export.kind != DeclKind::Agent).then(|| what_it_is(used.export.kind, true))),
                    kind => Some(what_it_is(kind, false)),
                },
                Some(Binding::BuiltIn(_)) => Some("built into Corvid".to_string()),
                Some(Binding::Local(_)) => Some("a local name".to_string()),
            };
            if let Some(what) = what {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ScheduleTargetNotAnAgent { target: schedule.target.name.clone(), what },
                    schedule.target.span,
                ));
                continue;
            }
            let _ = self.check_expr(&schedule.target_call());
        }
    }
}

/// What a declaration of `kind` is, in a sentence's words, with the word
/// every message uses for it (`DeclKind::label`).
fn what_it_is(kind: DeclKind, imported: bool) -> String {
    if kind == DeclKind::Import {
        return "a module imported whole".to_string();
    }
    let label = match kind {
        DeclKind::Fn => "calc",
        kind => kind.label(),
    };
    let article = if label.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    let from = if imported { " imported with `use`" } else { "" };
    format!("{article} {label}{from}")
}
