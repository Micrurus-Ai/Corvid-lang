//! Whether an agent can reach an `approve`, used for the start-up listing
//! and for held routes.

use corvid_ir::{IrFile, IrStmt};

/// 33Q9 helper — return true when executing `agent_name` can reach an
/// `IrStmt::Approve`, following agent calls transitively. Used by the
/// serve startup banner to label routes as approval-gated vs not.
///
/// Slice 52a made every route dispatch through a synthetic handler
/// agent whose body is `return <handler>(...)`, so the `approve`
/// boundary usually lives one call deeper than the handler agent
/// itself — the detection must follow agent calls or it under-reports
/// every real route. A `visited` set bounds recursion through cycles.
/// Exotic expression forms (stream combinators, replay) fall through
/// to `false`: a conservative under-count with no false positives,
/// matching the label's original contract.
pub(super) fn agent_body_contains_approve(ir: &IrFile, agent_name: &str) -> bool {
    let mut visited = std::collections::HashSet::new();
    agent_reaches_approve(ir, agent_name, &mut visited)
}

fn agent_reaches_approve(
    ir: &IrFile,
    agent_name: &str,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    if !visited.insert(agent_name.to_string()) {
        return false;
    }
    match ir.agents.iter().find(|a| a.name == agent_name) {
        Some(agent) => block_reaches_approve(ir, &agent.body, visited),
        None => false,
    }
}

fn block_reaches_approve(
    ir: &IrFile,
    block: &corvid_ir::IrBlock,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    block
        .stmts
        .iter()
        .any(|s| stmt_reaches_approve(ir, s, visited))
}

fn stmt_reaches_approve(
    ir: &IrFile,
    stmt: &IrStmt,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    match stmt {
        IrStmt::Approve { .. } => true,
        IrStmt::Let { value, .. }
        | IrStmt::Yield { value, .. }
        | IrStmt::Destructure { value, .. }
        | IrStmt::Assign { value, .. } => expr_reaches_approve(ir, value, visited),
        IrStmt::Expr { expr, .. } => expr_reaches_approve(ir, expr, visited),
        IrStmt::Return { value, .. } => {
            value.as_ref().is_some_and(|e| expr_reaches_approve(ir, e, visited))
        }
        IrStmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            expr_reaches_approve(ir, cond, visited)
                || block_reaches_approve(ir, then_block, visited)
                || else_block
                    .as_ref()
                    .is_some_and(|b| block_reaches_approve(ir, b, visited))
        }
        IrStmt::For { iter, body, .. } => {
            expr_reaches_approve(ir, iter, visited) || block_reaches_approve(ir, body, visited)
        }
        IrStmt::While { cond, body, .. } => {
            expr_reaches_approve(ir, cond, visited) || block_reaches_approve(ir, body, visited)
        }
        IrStmt::Atomic { body, .. } => block_reaches_approve(ir, body, visited),
        IrStmt::Parallel { arms, .. } => arms
            .iter()
            .any(|arm| expr_reaches_approve(ir, &arm.call, visited)),
        IrStmt::Break { .. }
        | IrStmt::Continue { .. }
        | IrStmt::Pass { .. }
        | IrStmt::Dup { .. }
        | IrStmt::Drop { .. } => false,
    }
}

fn expr_reaches_approve(
    ir: &IrFile,
    expr: &corvid_ir::IrExpr,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    use corvid_ir::{IrCallKind, IrExprKind};
    match &expr.kind {
        IrExprKind::Call {
            kind: IrCallKind::Agent { .. },
            callee_name,
            args,
        } => {
            agent_reaches_approve(ir, callee_name, visited)
                || args.iter().any(|a| expr_reaches_approve(ir, a, visited))
        }
        IrExprKind::Call { args, .. } => {
            args.iter().any(|a| expr_reaches_approve(ir, a, visited))
        }
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            expr_reaches_approve(ir, receiver, visited)
                || args.iter().any(|a| expr_reaches_approve(ir, a, visited))
        }
        IrExprKind::FieldAccess { target, .. } => expr_reaches_approve(ir, target, visited),
        IrExprKind::Index { target, index } => {
            expr_reaches_approve(ir, target, visited) || expr_reaches_approve(ir, index, visited)
        }
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            expr_reaches_approve(ir, left, visited) || expr_reaches_approve(ir, right, visited)
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
            expr_reaches_approve(ir, operand, visited)
        }
        IrExprKind::Match { scrutinee, arms } => {
            expr_reaches_approve(ir, scrutinee, visited)
                || arms.iter().any(|arm| {
                    arm.guard
                        .as_ref()
                        .is_some_and(|g| expr_reaches_approve(ir, g, visited))
                        || expr_reaches_approve(ir, &arm.body, visited)
                })
        }
        IrExprKind::StructLiteral { fields, spread, .. } => {
            fields
                .iter()
                .any(|(_, e)| expr_reaches_approve(ir, e, visited))
                || spread
                    .as_ref()
                    .is_some_and(|s| expr_reaches_approve(ir, s, visited))
        }
        IrExprKind::Lambda { body, .. } => expr_reaches_approve(ir, body, visited),
        IrExprKind::MapLiteral { keys, values } => {
            keys.iter().chain(values.iter()).any(|e| expr_reaches_approve(ir, e, visited))
        }
        IrExprKind::List { items } => {
            items.iter().any(|e| expr_reaches_approve(ir, e, visited))
        }
        IrExprKind::UnwrapGrounded { value } => expr_reaches_approve(ir, value, visited),
        IrExprKind::ResultOk { inner }
        | IrExprKind::ResultErr { inner }
        | IrExprKind::OptionSome { inner }
        | IrExprKind::TryPropagate { inner }
        | IrExprKind::TrustBoundary { inner } => expr_reaches_approve(ir, inner, visited),
        IrExprKind::Ask { prompt, .. } => expr_reaches_approve(ir, prompt, visited),
        IrExprKind::Choose { options } => expr_reaches_approve(ir, options, visited),
        IrExprKind::TryRetry { body, fallback, .. } => {
            expr_reaches_approve(ir, body, visited)
                || fallback
                    .as_ref()
                    .is_some_and(|f| expr_reaches_approve(ir, f, visited))
        }
        // Literals, locals, decls, option-none, weak/stream combinators,
        // and replay fall through: no agent call reachable through them
        // in a route handler (conservative under-count, no false positive).
        _ => false,
    }
}

/// Whether any route or action of `ir` can hold a request for approval.
pub(super) fn approval_gated(ir: &IrFile) -> bool {
    ir.actions.iter().any(|action| action.approval.is_some())
        || ir.servers.iter().flat_map(|server| server.routes.iter()).any(|route| route.approval_policy.is_some())
}
