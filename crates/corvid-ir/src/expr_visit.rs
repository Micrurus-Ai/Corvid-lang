//! Visiting every expression in an IR file's agent bodies, read-only.
//!
//! The walk calls the visitor on each expression before its
//! sub-expressions, including the values inside a table query's
//! condition. Every match is exhaustive, so a new statement or expression
//! kind fails to compile here until it is walked, and no pass that relies
//! on seeing every expression (such as deriving a table's indexes from
//! its queries) can silently miss one.

use crate::types::{IrBlock, IrExpr, IrExprKind, IrFile, IrMatchArm, IrPathSeg, IrReplayArm, IrStmt};

/// Call `visit` with the agent's name and every expression in that
/// agent's body, for each agent in `file`.
pub fn for_each_expr(file: &IrFile, visit: &mut dyn FnMut(&str, &IrExpr)) {
    for agent in &file.agents {
        walk_block(&agent.body, &mut |expr| visit(&agent.name, expr));
    }
}

/// Call `visit` with every expression in `agent`'s body.
pub fn for_each_agent_expr(agent: &crate::types::IrAgent, visit: &mut dyn FnMut(&IrExpr)) {
    walk_block(&agent.body, visit);
}

fn walk_block(block: &IrBlock, visit: &mut dyn FnMut(&IrExpr)) {
    for stmt in &block.stmts {
        walk_stmt(stmt, visit);
    }
}

/// Call `visit` on every expression inside `stmt`, each before its
/// sub-expressions.
pub fn walk_stmt(stmt: &IrStmt, visit: &mut dyn FnMut(&IrExpr)) {
    match stmt {
        IrStmt::Let { value, .. } | IrStmt::Yield { value, .. } | IrStmt::Destructure { value, .. } => walk_expr(value, visit),
        IrStmt::Return { value, .. } => {
            if let Some(value) = value {
                walk_expr(value, visit);
            }
        }
        IrStmt::If { cond, then_block, else_block, .. } => {
            walk_expr(cond, visit);
            walk_block(then_block, visit);
            if let Some(else_block) = else_block {
                walk_block(else_block, visit);
            }
        }
        IrStmt::For { iter, body, .. } => {
            walk_expr(iter, visit);
            walk_block(body, visit);
        }
        IrStmt::While { cond, body, .. } => {
            walk_expr(cond, visit);
            walk_block(body, visit);
        }
        IrStmt::Parallel { arms, .. } => {
            for arm in arms {
                walk_expr(&arm.call, visit);
            }
        }
        IrStmt::Atomic { body, .. } => walk_block(body, visit),
        IrStmt::Approve { args, .. } => walk_exprs(args, visit),
        IrStmt::Expr { expr, .. } => walk_expr(expr, visit),
        IrStmt::Assign { path, value, .. } => {
            for seg in path {
                match seg {
                    IrPathSeg::Field(_) => {}
                    IrPathSeg::Index(index) => walk_expr(index, visit),
                }
            }
            walk_expr(value, visit);
        }
        IrStmt::Break { .. } | IrStmt::Continue { .. } | IrStmt::Pass { .. } | IrStmt::Dup { .. } | IrStmt::Drop { .. } => {}
    }
}

/// Call `visit` on `expr` and then on every expression inside it.
pub fn walk_expr(expr: &IrExpr, visit: &mut dyn FnMut(&IrExpr)) {
    visit(expr);
    for_each_child(expr, &mut |child| walk_expr(child, visit));
}

/// Call `visit` on each expression directly inside `expr`, and no deeper:
/// what a pass that judges an expression by where it is used walks. The
/// match is exhaustive, as the whole walk is.
pub fn for_each_child(expr: &IrExpr, visit: &mut dyn FnMut(&IrExpr)) {
    match &expr.kind {
        IrExprKind::Literal(_) | IrExprKind::Local { .. } | IrExprKind::Decl { .. } | IrExprKind::OptionNone => {}
        IrExprKind::Call { args, .. } => visit_each(args, visit),
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            visit(receiver);
            visit_each(args, visit);
        }
        IrExprKind::FieldAccess { target, .. } => visit(target),
        IrExprKind::Index { target, index } => {
            visit(target);
            visit(index);
        }
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            visit(left);
            visit(right);
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => visit(operand),
        IrExprKind::Match { scrutinee, arms } => {
            visit(scrutinee);
            for IrMatchArm { guard, body, .. } in arms {
                if let Some(guard) = guard {
                    visit(guard);
                }
                visit(body);
            }
        }
        IrExprKind::StructLiteral { fields, spread, .. } => {
            for (_, value) in fields {
                visit(value);
            }
            if let Some(spread) = spread {
                visit(spread);
            }
        }
        IrExprKind::Lambda { body, .. } => visit(body),
        IrExprKind::ParallelFor { iterable, limit, body, .. } => {
            visit(iterable);
            visit(limit);
            visit(body);
        }
        IrExprKind::MapLiteral { keys, values } => {
            visit_each(keys, visit);
            visit_each(values, visit);
        }
        IrExprKind::List { items } => visit_each(items, visit),
        IrExprKind::Ask { prompt, .. } => visit(prompt),
        IrExprKind::UnwrapGrounded { value: inner }
        | IrExprKind::WeakNew { strong: inner }
        | IrExprKind::WeakUpgrade { weak: inner }
        | IrExprKind::StreamSplitBy { stream: inner, .. }
        | IrExprKind::StreamMerge { groups: inner, .. }
        | IrExprKind::StreamOrderedBy { stream: inner, .. }
        | IrExprKind::StreamResumeToken { stream: inner }
        | IrExprKind::ResumeStream { token: inner, .. }
        | IrExprKind::ResultOk { inner }
        | IrExprKind::ResultErr { inner }
        | IrExprKind::OptionSome { inner }
        | IrExprKind::Choose { options: inner }
        | IrExprKind::TryPropagate { inner }
        | IrExprKind::TrustBoundary { inner } => visit(inner),
        IrExprKind::Outage(outage) => {
            if let crate::IrOutage::Checked(inner) | crate::IrOutage::PendingFor(inner) = outage {
                visit(inner);
            }
        }
        IrExprKind::TryRetry { body, fallback, .. } => {
            visit(body);
            if let Some(fallback) = fallback {
                visit(fallback);
            }
        }
        IrExprKind::Replay { trace, arms, else_body } => {
            visit(trace);
            for IrReplayArm { body, .. } in arms {
                visit(body);
            }
            visit(else_body);
        }
        IrExprKind::PageNew { items, next_cursor } => {
            visit(items);
            visit(next_cursor);
        }
        IrExprKind::TableOp { args, .. } => visit_each(args, visit),
        IrExprKind::TableQuery { filter, nearest, take, .. } => {
            if let Some(filter) = filter {
                for value in filter.values() {
                    visit(value);
                }
            }
            if let Some(nearest) = nearest {
                visit(&nearest.query);
            }
            if let Some(take) = take {
                visit(take);
            }
        }
    }
}

fn visit_each(exprs: &[IrExpr], visit: &mut dyn FnMut(&IrExpr)) {
    for expr in exprs {
        visit(expr);
    }
}

fn walk_exprs(exprs: &[IrExpr], visit: &mut dyn FnMut(&IrExpr)) {
    for expr in exprs {
        walk_expr(expr, visit);
    }
}
