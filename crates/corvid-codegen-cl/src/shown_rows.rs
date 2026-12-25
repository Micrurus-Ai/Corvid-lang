//! `items.show_each(draw)` in native code
//! (docs/proposals/one-row-that-cannot-be-shown.md).
//!
//! The call becomes a loop the compiler adds to the program, as `map`'s
//! does (`list_transform_loop`), which draws each item through a function
//! of its own:
//!
//! ```text
//! loop(list):                      row(item, position, of):
//!     result = []                      drawn = draw(item)
//!     of = list.length()               if a stop is held:
//!     position = 0                         return <Corvid's mark>
//!     for item in list:                return drawn
//!         position += 1
//!         result.append(row(item, position, of))
//!     return result
//! ```
//!
//! The row's function opens a row scope as it begins and closes it as it
//! returns (`lowering/agent.rs`). Inside it a stop in pure code is held,
//! not the end of the program (the runtime's `ffi_bridge/row_scope.rs`),
//! and the calc, with every function it reaches, is compiled with the
//! tests a library's code has after each operation that can stop
//! ([`held_functions`], read by `OutagePlan::holds`), so it unwinds by
//! ordinary returns with every reference count exact. The row's function
//! then gives the mark, built from `corvid_runtime::row_not_shown`, the
//! markup the interpreter draws; closing the scope takes the stop and
//! records it through the function the interpreter records with.

use corvid_ast::{BinaryOp, Span};
use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrFile, IrLiteral, IrOutage, IrParam, IrStmt};
use corvid_resolve::{DefId, LocalId};
use corvid_types::{BuiltinMethodKind, Type};
use std::collections::{HashMap, HashSet};

const BASE: u32 = 1 << 30;
const LIST: LocalId = LocalId(BASE);
const RESULT: LocalId = LocalId(BASE + 1);
const OF: LocalId = LocalId(BASE + 2);
const POSITION: LocalId = LocalId(BASE + 3);
const ITEM: LocalId = LocalId(BASE + 4);
const DRAWN: LocalId = LocalId(BASE + 5);

/// The opening of a row function's name. A hyphen is in no name a
/// program declares, so no declared agent's lifted arm reads as one.
const ROW_PREFIX: &str = "__corvid_row-of-";

/// The name of the function drawing one row with `calc`, numbered `id`.
/// It ends as a lifted arm's name does, so a run's trace records no frame
/// for it, as the interpreter records none.
pub(crate) fn row_function_name(calc: &str, id: u32) -> String {
    format!("{ROW_PREFIX}{calc}_arm_{id}")
}

/// The calc a row function draws with, when `agent` names one.
pub(crate) fn row_function_calc(agent: &str) -> Option<&str> {
    let (calc, id) = agent.strip_prefix(ROW_PREFIX)?.rsplit_once("_arm_")?;
    id.parse::<u32>().ok().map(|_| calc)
}

/// The calc a `show_each` draws with: the declaration its argument names.
pub(crate) fn drawn_by(args: &[IrExpr]) -> Option<(DefId, &str)> {
    match args {
        [IrExpr { kind: IrExprKind::Decl { def_id, name }, .. }] => Some((*def_id, name.as_str())),
        _ => None,
    }
}

/// Each row function in `ir`, with the calc it draws with.
pub(crate) fn row_draws(ir: &IrFile) -> HashMap<DefId, String> {
    ir.agents.iter().filter_map(|agent| Some((agent.id, row_function_calc(&agent.name)?.to_string()))).collect()
}

/// The functions compiled to hold a stop: each calc a `show_each` draws
/// with, named where it is called or by the row function it became, and
/// every function those reach, through a call or a function named as a
/// value.
pub(crate) fn held_functions(ir: &IrFile) -> HashSet<DefId> {
    held_and_values(ir).0
}

/// Whether a function a row reaches calls a function value: then every
/// function that can be such a value is held too ([`held_functions`]),
/// and a lambda whose body can stop is compiled into one that holds it
/// (`outage_lift`), since which one runs is not known where it is called.
pub(crate) fn function_values_held(ir: &IrFile) -> bool {
    held_and_values(ir).1
}

/// The functions compiled to hold their stops, and whether function
/// values are among them. The roots are each calc a `show_each` draws
/// with and what each row function calls; then every function those
/// reach by a call or by naming it. When one of them calls a function
/// value (an item's field, a parameter, a list's element), the value may
/// have been made anywhere in the program, so every function named as a
/// value anywhere, and every lambda's lifted body, is held too, and so is
/// what they reach.
fn held_and_values(ir: &IrFile) -> (HashSet<DefId>, bool) {
    let agents: HashMap<DefId, &corvid_ir::IrAgent> = ir.agents.iter().map(|agent| (agent.id, agent)).collect();
    let mut roots = Vec::new();
    corvid_ir::for_each_expr(ir, &mut |_, e| {
        if let IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::ListShowEach, args, .. } = &e.kind {
            roots.extend(drawn_by(args).map(|(calc, _)| calc));
        }
    });
    for agent in &ir.agents {
        if row_function_calc(&agent.name).is_some() {
            roots.extend(reached_from(agent));
        }
    }
    let mut held = HashSet::new();
    let mut values = false;
    loop {
        while let Some(id) = roots.pop() {
            if !held.insert(id) {
                continue;
            }
            if let Some(agent) = agents.get(&id) {
                roots.extend(reached_from(agent).into_iter().filter(|reached| agents.contains_key(reached)));
            }
        }
        if values || !held.iter().filter_map(|id| agents.get(id)).any(|agent| calls_a_function_value(agent)) {
            break;
        }
        values = true;
        roots.extend(function_values(ir).into_iter().filter(|id| agents.contains_key(id)));
    }
    held.retain(|id| agents.contains_key(id));
    (held, values)
}

/// Whether `agent`'s body calls a function value, not a name.
fn calls_a_function_value(agent: &corvid_ir::IrAgent) -> bool {
    let mut found = false;
    corvid_ir::for_each_agent_expr(agent, &mut |e| {
        found |= matches!(&e.kind, IrExprKind::Call { kind: IrCallKind::ClosureLocal { .. } | IrCallKind::ClosureValue { .. }, .. });
    });
    found
}

/// Every function the program can hold as a value: each one named as a
/// value, and the agent each lambda's body was lifted into.
fn function_values(ir: &IrFile) -> Vec<DefId> {
    let mut found = Vec::new();
    corvid_ir::for_each_expr(ir, &mut |_, e| match &e.kind {
        IrExprKind::Decl { def_id, .. } => found.push(*def_id),
        IrExprKind::Lambda { body, .. } => {
            let call = match &body.kind {
                IrExprKind::Outage(corvid_ir::IrOutage::Checked(call)) => call.as_ref(),
                _ => body.as_ref(),
            };
            if let IrExprKind::Call { kind: IrCallKind::Agent { def_id }, .. } = &call.kind {
                found.push(*def_id);
            }
        }
        _ => {}
    });
    found
}

/// The functions `agent`'s body calls or names as a value.
fn reached_from(agent: &corvid_ir::IrAgent) -> Vec<DefId> {
    let mut reached = Vec::new();
    corvid_ir::for_each_agent_expr(agent, &mut |e| match &e.kind {
        IrExprKind::Call { kind: IrCallKind::Agent { def_id }, .. } | IrExprKind::Decl { def_id, .. } => reached.push(*def_id),
        _ => {}
    });
    reached
}

/// The loop that draws `receiver`'s items with the row function `row`,
/// giving `result`: its parameters and body.
pub(crate) fn loop_written_out(receiver: &Type, result: &Type, row: (DefId, &str), span: Span) -> (Vec<IrParam>, IrBlock) {
    let Type::List(element) = receiver else { unreachable!("the checker holds `show_each` to a list") };
    let local = |id: LocalId, name: &str, ty: &Type| IrExpr { kind: IrExprKind::Local { local_id: id, name: name.to_string() }, ty: ty.clone(), span };
    let int = |value: i64| IrExpr { kind: IrExprKind::Literal(IrLiteral::Int(value)), ty: Type::Int, span };
    let length = IrExpr {
        kind: IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::ListLength, receiver: Box::new(local(LIST, "list", receiver)), args: Vec::new() },
        ty: Type::Int,
        span,
    };
    let drawn = IrExpr {
        kind: IrExprKind::Call {
            kind: IrCallKind::Agent { def_id: row.0 },
            callee_name: row.1.to_string(),
            args: vec![local(ITEM, "item", element), local(POSITION, "position", &Type::Int), local(OF, "of", &Type::Int)],
        },
        ty: row_type(result).clone(),
        span,
    };
    let append = IrExpr {
        kind: IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::ListAppend, receiver: Box::new(local(RESULT, "result", result)), args: vec![drawn] },
        ty: Type::Nothing,
        span,
    };
    let body = vec![
        IrStmt::Let { local_id: RESULT, name: "result".into(), ty: result.clone(), value: IrExpr { kind: IrExprKind::List { items: Vec::new() }, ty: result.clone(), span }, span },
        IrStmt::Let { local_id: OF, name: "of".into(), ty: Type::Int, value: length, span },
        IrStmt::Let { local_id: POSITION, name: "position".into(), ty: Type::Int, value: int(0), span },
        IrStmt::For {
            var_local: ITEM,
            var_name: "item".into(),
            iter: local(LIST, "list", receiver),
            body: IrBlock {
                stmts: vec![
                    IrStmt::Assign { local_id: POSITION, root_ty: Type::Int, name: "position".into(), path: Vec::new(), op: Some(BinaryOp::Add), value: int(1), span },
                    IrStmt::Expr { expr: append, span },
                ],
                span,
            },
            walks_its_own_copy: false,
            span,
        },
        IrStmt::Return { value: Some(local(RESULT, "result", result)), span, status: None },
    ];
    (vec![IrParam { name: "list".into(), local_id: LIST, ty: receiver.clone(), refinement: None, span }], IrBlock { stmts: body, span })
}

/// The function that draws one item of `receiver` with `calc`, giving one
/// row of `result`: its parameters and body.
pub(crate) fn row_written_out(receiver: &Type, result: &Type, calc: (DefId, &str), span: Span) -> (Vec<IrParam>, IrBlock) {
    let Type::List(element) = receiver else { unreachable!("the checker holds `show_each` to a list") };
    let row = row_type(result);
    let local = |id: LocalId, name: &str, ty: &Type| IrExpr { kind: IrExprKind::Local { local_id: id, name: name.to_string() }, ty: ty.clone(), span };
    let param = |id: LocalId, name: &str, ty: &Type| IrParam { name: name.to_string(), local_id: id, ty: ty.clone(), refinement: None, span };
    let drawn = IrExpr {
        kind: IrExprKind::Call { kind: IrCallKind::Agent { def_id: calc.0 }, callee_name: calc.1.to_string(), args: vec![local(ITEM, "item", element)] },
        ty: row.clone(),
        span,
    };
    // Checked: the function tests the slot itself, right after, so the
    // call's lowering does not stop the program on a held stop.
    let drawn = IrExpr { kind: IrExprKind::Outage(IrOutage::Checked(Box::new(drawn))), ty: row.clone(), span };
    let held = IrExpr { kind: IrExprKind::Outage(IrOutage::Pending), ty: Type::Bool, span };
    let body = vec![
        IrStmt::Let { local_id: DRAWN, name: "drawn".into(), ty: row.clone(), value: drawn, span },
        IrStmt::If {
            cond: held,
            then_block: IrBlock { stmts: vec![IrStmt::Return { value: Some(mark(row, span)), span, status: None }], span },
            else_block: None,
            span,
        },
        IrStmt::Return { value: Some(local(DRAWN, "drawn", row)), span, status: None },
    ];
    let params = vec![param(ITEM, "item", element), param(POSITION, "position", &Type::Int), param(OF, "of", &Type::Int)];
    (params, IrBlock { stmts: body, span })
}

/// One row of a `show_each`'s answer.
pub(crate) fn row_type(result: &Type) -> &Type {
    match result {
        Type::List(row) => row,
        other => other,
    }
}

/// Corvid's mark as a row of type `row` is: a `View` holding the mark's
/// markup, or a table's row holding that one view.
fn mark(row: &Type, span: Span) -> IrExpr {
    let view = |ty: &Type| {
        // `View` is named from `std:ui`, so it may still read as imported
        // here; both spellings are the one record (`imported_record`).
        let def_id = match ty {
            Type::Struct(def_id) => def_id,
            Type::ImportedStruct(imported) => &imported.def_id,
            other => unreachable!("the checker holds `show_each` to views, not `{other:?}`"),
        };
        let html = IrExpr { kind: IrExprKind::Literal(IrLiteral::String(corvid_runtime::row_not_shown::mark_html())), ty: Type::String, span };
        IrExpr { kind: IrExprKind::Call { kind: IrCallKind::StructConstructor { def_id: *def_id }, callee_name: "View".into(), args: vec![html] }, ty: ty.clone(), span }
    };
    match row {
        Type::List(cell) => IrExpr { kind: IrExprKind::List { items: vec![view(cell)] }, ty: row.clone(), span },
        other => view(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_function_is_named_for_its_calc_and_no_declared_agent_reads_as_one() {
        let name = row_function_name("amount_row", 7);
        assert_eq!(row_function_calc(&name), Some("amount_row"));
        assert!(crate::outage_lift::is_lifted_arm(&name), "a row function has no frame of its own");
        assert_eq!(row_function_calc("__corvid_row_x_arm_5"), None, "a declared agent `row_x`'s lifted arm is not a row function");
    }
}
