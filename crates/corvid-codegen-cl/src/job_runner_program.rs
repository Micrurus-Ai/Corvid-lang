//! The program a job runner compiles (worker tools WT-3): the program
//! without the agents native code cannot run because they take a `Caller`,
//! and without every agent that reaches one. An action's `requires` is
//! checked against its `Caller`, which only the interpreter does. A job
//! never runs an action's body; actions keep their path on the
//! interpreter. So a program with such an action still gets a runner for
//! its other agents, and a job naming a left-out agent is refused by name.

use std::collections::BTreeMap;

use corvid_ir::{IrExprKind, IrFile};
use corvid_resolve::DefId;

/// The agents a job runner leaves out, each with why.
pub fn job_runner_exclusions(ir: &IrFile) -> BTreeMap<DefId, String> {
    let mut excluded: BTreeMap<DefId, String> = ir
        .agents
        .iter()
        .filter(|agent| agent.params.iter().any(|param| corvid_types::action_input::is_caller(&param.ty)))
        .map(|agent| (agent.id, "it takes a `Caller`, whose action policy only the interpreter checks yet".to_string()))
        .collect();
    let name_of = |id: DefId| ir.agents.iter().find(|agent| agent.id == id).map(|agent| agent.name.clone()).unwrap_or_default();
    loop {
        let mut added = Vec::new();
        for agent in ir.agents.iter().filter(|agent| !excluded.contains_key(&agent.id)) {
            let mut reached = None;
            corvid_ir::for_each_agent_expr(agent, &mut |expr| {
                if reached.is_some() {
                    return;
                }
                let target = match &expr.kind {
                    IrExprKind::Call { kind: corvid_ir::IrCallKind::Agent { def_id }, .. } => Some(*def_id),
                    IrExprKind::Decl { def_id, .. } => Some(*def_id),
                    _ => None,
                };
                reached = target.filter(|id| excluded.contains_key(id));
            });
            if let Some(target) = reached {
                added.push((agent.id, format!("it calls `{}`, which a job runner leaves out", name_of(target))));
            }
        }
        if added.is_empty() {
            return excluded;
        }
        excluded.extend(added);
    }
}

/// `ir` without the agents [`job_runner_exclusions`] leaves out, and
/// without the actions whose bodies they are.
pub fn job_runner_program(ir: &IrFile) -> IrFile {
    let excluded = job_runner_exclusions(ir);
    let mut program = ir.clone();
    program.agents.retain(|agent| !excluded.contains_key(&agent.id));
    program.actions.retain(|action| !excluded.contains_key(&action.agent));
    program
}
