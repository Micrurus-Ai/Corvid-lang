//! Visiting every place a statement names a local: where it is bound
//! (`x = ...`, a loop's variable, a pattern, a lambda's parameter, a
//! parallel arm, a caught failure, a replay capture) and where it is read
//! or assigned.
//!
//! A pass that renames a local in a stretch of code visits each slot and
//! rewrites the ones it means. Every match is exhaustive, so a new
//! statement or expression kind fails to compile here until its locals are
//! visited, and a rename can never silently miss one.

use crate::types::{
    IrBlock, IrCallKind, IrExpr, IrExprKind, IrMatchArm, IrPathSeg, IrPattern, IrReplayArm, IrReplayToolArgPattern, IrStmt,
};
use corvid_resolve::LocalId;

/// Call `visit` on every local slot in `stmt`, nested blocks and
/// expressions included.
pub fn for_each_local_mut(stmt: &mut IrStmt, visit: &mut dyn FnMut(&mut LocalId)) {
    match stmt {
        IrStmt::Let { local_id, value, .. } => {
            visit(local_id);
            visit_expr(value, visit);
        }
        IrStmt::Return { value, .. } => {
            if let Some(value) = value {
                visit_expr(value, visit);
            }
        }
        IrStmt::Yield { value, .. } => visit_expr(value, visit),
        IrStmt::If { cond, then_block, else_block, .. } => {
            visit_expr(cond, visit);
            visit_block(then_block, visit);
            if let Some(else_block) = else_block {
                visit_block(else_block, visit);
            }
        }
        IrStmt::For { var_local, iter, body, .. } => {
            visit(var_local);
            visit_expr(iter, visit);
            visit_block(body, visit);
        }
        IrStmt::Parallel { arms, .. } => {
            for arm in arms {
                visit(&mut arm.local_id);
                visit_expr(&mut arm.call, visit);
            }
        }
        IrStmt::Destructure { value, bindings, .. } => {
            for binding in bindings {
                visit(&mut binding.local_id);
            }
            visit_expr(value, visit);
        }
        IrStmt::Atomic { body, .. } => visit_block(body, visit),
        IrStmt::While { cond, body, .. } => {
            visit_expr(cond, visit);
            visit_block(body, visit);
        }
        IrStmt::Approve { args, .. } => visit_exprs(args, visit),
        IrStmt::Expr { expr, .. } => visit_expr(expr, visit),
        IrStmt::Assign { local_id, path, value, .. } => {
            visit(local_id);
            for seg in path {
                match seg {
                    IrPathSeg::Field(_) => {}
                    IrPathSeg::Index(index) => visit_expr(index, visit),
                }
            }
            visit_expr(value, visit);
        }
        IrStmt::Dup { local_id, .. } | IrStmt::Drop { local_id, .. } => visit(local_id),
        IrStmt::Break { .. } | IrStmt::Continue { .. } | IrStmt::Pass { .. } => {}
    }
}

/// Call `visit` on every local slot in `expr`, as [`for_each_local_mut`]
/// visits a statement's.
pub fn for_each_local_in_expr_mut(expr: &mut IrExpr, visit: &mut dyn FnMut(&mut LocalId)) {
    visit_expr(expr, visit);
}

fn visit_block(block: &mut IrBlock, visit: &mut dyn FnMut(&mut LocalId)) {
    for stmt in &mut block.stmts {
        for_each_local_mut(stmt, visit);
    }
}

fn visit_pattern(pattern: &mut IrPattern, visit: &mut dyn FnMut(&mut LocalId)) {
    match pattern {
        IrPattern::Wildcard | IrPattern::Literal(_) | IrPattern::None_ => {}
        IrPattern::Bind { local_id, .. } => visit(local_id),
        IrPattern::At { local_id, inner, .. } => {
            visit(local_id);
            visit_pattern(inner, visit);
        }
        IrPattern::Variant { args, .. } => {
            for arg in args {
                visit_pattern(arg, visit);
            }
        }
        IrPattern::Some_(inner) | IrPattern::Ok_(inner) | IrPattern::Err_(inner) => visit_pattern(inner, visit),
        IrPattern::Record { fields } => {
            for (_, field) in fields {
                visit_pattern(field, visit);
            }
        }
    }
}

fn visit_expr(expr: &mut IrExpr, visit: &mut dyn FnMut(&mut LocalId)) {
    match &mut expr.kind {
        IrExprKind::Literal(_) | IrExprKind::Decl { .. } | IrExprKind::OptionNone => {}
        IrExprKind::Local { local_id, .. } => visit(local_id),
        IrExprKind::Call { kind, args, .. } => {
            match kind {
                IrCallKind::ClosureLocal { local_id, .. } => visit(local_id),
                IrCallKind::Prompt { route_arm, .. } => {
                    if let Some(route_arm) = route_arm {
                        visit(route_arm);
                    }
                }
                IrCallKind::ClosureValue { .. }
                | IrCallKind::Tool { .. }
                | IrCallKind::Agent { .. }
                | IrCallKind::Fixture { .. }
                | IrCallKind::EnumConstructor { .. }
                | IrCallKind::StructConstructor { .. }
                | IrCallKind::Model { .. }
                | IrCallKind::Tokenizer { .. }
                | IrCallKind::Transcribe { .. }
                | IrCallKind::Rerank { .. }
                | IrCallKind::Embed { .. }
                | IrCallKind::TranscribeHosted { .. }
                | IrCallKind::Speak { .. }
                | IrCallKind::Draw { .. }
                | IrCallKind::Unknown => {}
            }
            visit_exprs(args, visit);
        }
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            visit_expr(receiver, visit);
            visit_exprs(args, visit);
        }
        IrExprKind::FieldAccess { target, .. } => visit_expr(target, visit),
        IrExprKind::Index { target, index } => {
            visit_expr(target, visit);
            visit_expr(index, visit);
        }
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            visit_expr(left, visit);
            visit_expr(right, visit);
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => visit_expr(operand, visit),
        IrExprKind::Match { scrutinee, arms } => {
            visit_expr(scrutinee, visit);
            for IrMatchArm { pattern, guard, body, .. } in arms {
                visit_pattern(pattern, visit);
                if let Some(guard) = guard {
                    visit_expr(guard, visit);
                }
                visit_expr(body, visit);
            }
        }
        IrExprKind::StructLiteral { fields, spread, .. } => {
            for (_, value) in fields {
                visit_expr(value, visit);
            }
            if let Some(spread) = spread {
                visit_expr(spread, visit);
            }
        }
        IrExprKind::Lambda { params, body, .. } => {
            for param in params {
                visit(&mut param.local_id);
            }
            visit_expr(body, visit);
        }
        IrExprKind::ParallelFor { var_local, iterable, limit, body, .. } => {
            visit(var_local);
            visit_expr(iterable, visit);
            visit_expr(limit, visit);
            visit_expr(body, visit);
        }
        IrExprKind::MapLiteral { keys, values } => {
            visit_exprs(keys, visit);
            visit_exprs(values, visit);
        }
        IrExprKind::List { items } => visit_exprs(items, visit),
        IrExprKind::Ask { prompt, .. } => visit_expr(prompt, visit),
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
        | IrExprKind::TrustBoundary { inner } => visit_expr(inner, visit),
        IrExprKind::Outage(outage) => {
            if let crate::IrOutage::Checked(inner) | crate::IrOutage::PendingFor(inner) = outage {
                visit_expr(inner, visit);
            }
        }
        IrExprKind::TryRetry { body, fallback, failure, .. } => {
            visit_expr(body, visit);
            if let Some(failure) = failure {
                visit(failure);
            }
            if let Some(fallback) = fallback {
                visit_expr(fallback, visit);
            }
        }
        IrExprKind::Replay { trace, arms, else_body } => {
            visit_expr(trace, visit);
            for IrReplayArm { pattern, capture, body, .. } in arms {
                if let crate::types::IrReplayPattern::Tool { arg: IrReplayToolArgPattern::Capture(capture), .. } = pattern {
                    visit(&mut capture.local_id);
                }
                if let Some(capture) = capture {
                    visit(&mut capture.local_id);
                }
                visit_expr(body, visit);
            }
            visit_expr(else_body, visit);
        }
        IrExprKind::PageNew { items, next_cursor } => {
            visit_expr(items, visit);
            visit_expr(next_cursor, visit);
        }
        IrExprKind::TableOp { args, .. } => visit_exprs(args, visit),
        IrExprKind::TableQuery { filter, nearest, take, .. } => {
            if let Some(filter) = filter {
                filter.for_each_value_mut(&mut |value| visit_expr(value, visit));
            }
            if let Some(nearest) = nearest {
                visit_expr(&mut nearest.query, visit);
            }
            if let Some(take) = take {
                visit_expr(take, visit);
            }
        }
    }
}

fn visit_exprs(exprs: &mut [IrExpr], visit: &mut dyn FnMut(&mut LocalId)) {
    for expr in exprs {
        visit_expr(expr, visit);
    }
}
