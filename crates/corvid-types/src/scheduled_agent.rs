//! The agent a schedule runs, as the compiler bound it.
//!
//! The resolver binds a schedule's target where it binds a call's callee,
//! and the checker checks the target as the call each run makes, recording
//! an agent a `use` name brings in from another module where every imported
//! call is recorded (`Checked::imported_calls`). This reads that answer. A
//! reader of a schedule (the application contract, `corvid schedule run`)
//! asks here which agent it runs, never looks the written name up itself:
//! the written name can be a `use ... as` name that no agent has.

use crate::checker::{Checked, ImportedCallKind, ImportedCallTarget};
use corvid_ast::ScheduleDecl;
use corvid_resolve::{Binding, DeclKind, DefId, Resolved};

/// The agent a schedule runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledAgent<'c> {
    /// An agent of the schedule's own file.
    Local(DefId),
    /// An agent of another module, brought in with `use`.
    Imported(&'c ImportedCallTarget),
}

impl ScheduledAgent<'_> {
    /// The agent's own name, the one the program's compiled form has it by.
    /// A job names an imported agent by its module as well
    /// (`corvid_ir::IrFile::job_name_in`), since another file may declare
    /// an agent of the same name.
    pub fn agent_name(&self, resolved: &Resolved) -> String {
        match self {
            ScheduledAgent::Local(id) => resolved.symbols.get(*id).name.clone(),
            ScheduledAgent::Imported(target) => target.name.clone(),
        }
    }
}

/// The agent `schedule` runs, or `None` when its target is not an agent
/// (which the checker refuses: `E0284`, or an unknown name).
pub fn scheduled_agent<'c>(schedule: &ScheduleDecl, resolved: &Resolved, checked: &'c Checked) -> Option<ScheduledAgent<'c>> {
    if let Some(target) = checked.imported_calls.get(&schedule.target.span) {
        return (target.kind == ImportedCallKind::Agent).then_some(ScheduledAgent::Imported(target));
    }
    match resolved.bindings.get(&schedule.target.span) {
        Some(Binding::Decl(id)) if resolved.symbols.get(*id).kind == DeclKind::Agent => Some(ScheduledAgent::Local(*id)),
        _ => None,
    }
}
