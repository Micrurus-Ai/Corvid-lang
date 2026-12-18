//! Which calc rules native code cannot hold yet: those of a type the
//! program decodes (`docs/proposals/calc-refinements.md`, "Native code, in
//! detail").
//!
//! Native code runs a field's rule where a record or variant is built and
//! where a field is assigned. A value it decodes (an argument from outside,
//! a tool's or a prompt's answer, a table row, `json.decode`) is built by
//! the runtime's decoder, which cannot run a compiled rule yet and refuses
//! every value of such a field. So a program that decodes a type holding a
//! calc rule is refused for native code, by the rule's name, until the
//! decoder calls the compiled rule. The interpreter runs it.
//!
//! A built server's route runner decodes a route's `query`, form and
//! `body`, and an action's input, with the rules left to it, and runs each
//! rule through the program's compiled entries, as `corvid serve` does
//! (step b). Those agents' parameters are held, so they are not counted.
//! Every other agent's parameters are judged generously, as any agent may
//! be a job, whose arguments both engines' decoders refuse alike for now.

use corvid_ir::{IrExprKind, IrFile, IrType};
use corvid_resolve::DefId;
use corvid_types::{BuiltinMethodKind, Type};
use std::collections::HashMap;

/// The first calc-refined field, as `(Owner.field, calc)`, in a type that
/// native code would decode in `ir`.
pub(crate) fn decoded_calc_rule(ir: &IrFile) -> Option<(String, String)> {
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let held_by_the_route_runner = |agent: &corvid_ir::IrAgent| {
        ir.actions.iter().any(|action| action.agent == agent.id)
            || ir.servers.iter().flat_map(|server| &server.routes).any(|route| route.handler_agent == agent.name)
    };
    let mut decoded: Vec<Type> = Vec::new();
    for agent in &ir.agents {
        if !held_by_the_route_runner(agent) {
            decoded.extend(agent.params.iter().map(|param| param.ty.clone()));
        }
        corvid_ir::for_each_agent_expr(agent, &mut |expr| {
            match &expr.kind {
                IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::JsonDecode | BuiltinMethodKind::JsonDecodeStrict, .. } => {
                    decoded.push(expr.ty.clone());
                }
                // A table's rows are decoded from what the database holds.
                IrExprKind::TableOp { table, .. } | IrExprKind::TableQuery { table, .. } => decoded.push(Type::Struct(table.def_id)),
                _ => {}
            }
        });
    }
    decoded.extend(ir.tools.iter().map(|tool| tool.return_ty.clone()));
    decoded.extend(ir.prompts.iter().map(|prompt| prompt.return_ty.clone()));
    decoded.iter().find_map(|ty| {
        corvid_public_json::reachable_types(ty, &types_by_id).into_iter().find_map(|decl| {
            let fields = decl.fields.iter().map(|field| (decl.name.as_str(), field));
            let payloads = decl.variants.iter().flat_map(|variant| variant.fields.iter().map(move |field| (variant.name.as_str(), field)));
            fields.chain(payloads).find_map(|(owner, field)| {
                let rule = field.refinement.as_ref()?.calc()?;
                Some((format!("{owner}.{}", field.name), rule.name.clone()))
            })
        })
    })
}
