//! Lift each guard of a prompt's `route:` into an agent of its own, for
//! native code (native prompt routes GR-1).
//!
//! The interpreter evaluates a guard with the prompt's parameters bound to
//! the call's arguments. Native code calls the guard instead: each guard
//! becomes `__corvid_route_<prompt>_arm_<i>(prompt params) -> Bool`, whose
//! body returns the guard, so the guard sees the parameters by name as on
//! the interpreter. The outage expansion then calls these agents before a
//! guarded prompt call and passes the arm that held (see
//! `dup_drop/propagation.rs`), so the ownership pass, which runs after,
//! places their retains and releases like any call's.
//!
//! A lifted guard is named like a lifted arm, so a run's trace records no
//! agent frame for it, as the interpreter records none for a guard.

use corvid_ir::{IrAgent, IrBlock, IrFile, IrParam, IrRoutePattern, IrStmt};
use corvid_resolve::DefId;

/// The agent the guard of arm `arm` of `prompt`'s route is lifted into.
pub fn route_agent_name(prompt: &str, arm: usize) -> String {
    format!("__corvid_route_{prompt}_arm_{arm}")
}

/// `ir` with every route guard lifted into an agent, or `None` when no
/// prompt's route has a guard.
pub fn lift_prompt_routes(ir: &IrFile) -> Option<IrFile> {
    let mut used = crate::outage_lift::used_ids(ir);
    let mut next_id = u32::MAX;
    let mut lifted = Vec::new();
    for prompt in &ir.prompts {
        for (arm, route) in prompt.route.iter().enumerate() {
            let IrRoutePattern::Guard(guard) = &route.pattern else { continue };
            let name = route_agent_name(&prompt.name, arm);
            if ir.agents.iter().any(|agent| agent.name == name) {
                continue;
            }
            while used.contains(&next_id) {
                next_id -= 1;
            }
            used.insert(next_id);
            let span = guard.span;
            lifted.push(IrAgent {
                id: DefId(next_id),
                name,
                extern_abi: None,
                params: prompt
                    .params
                    .iter()
                    .map(|param| IrParam { refinement: None, ..param.clone() })
                    .collect(),
                return_ty: corvid_types::Type::Bool,
                cost_budget: None,
                wrapping_arithmetic: false,
                is_replayable: false,
                pure_fn: false,
                retry_max_attempts: None,
                retry_backoff_ms: None,
                idempotency_key_param: None,
                body: IrBlock { stmts: vec![IrStmt::Return { value: Some(guard.clone()), span, status: None }], span },
                span,
                source_hash: None,
                borrow_sig: None,
            });
        }
    }
    if lifted.is_empty() {
        return None;
    }
    let mut out = ir.clone();
    out.agents.extend(lifted);
    Some(out)
}
