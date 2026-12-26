use super::*;
use corvid_ir::{IrMatchArm, IrPattern};
use corvid_types::Type;

/// What the expansion needs to know about the agent it expands.
pub(crate) struct Cx<'a> {
    pub return_ty: &'a Type,
    /// Which calls can raise an outage (recoverable failures TE-3).
    pub outages: &'a crate::outage_plan::OutagePlan,
    /// Where an outage goes from here: out of the agent, or to the
    /// enclosing `try`.
    pub unwind: super::outage::Unwind,
    /// How many timed `try` attempts in this agent enclose this point: a
    /// `return` from here (`?`'s) ends that many deadlines first.
    pub open_deadlines: usize,
}

/// Expose early returns to ownership analysis. Hoist only across operands
/// that are evaluated on the same path, preserving left-to-right evaluation.
pub(super) fn expand_block(block: &mut IrBlock, cx: &Cx, next: &mut u32) {
    let mut output = Vec::with_capacity(block.stmts.len());
    for mut stmt in std::mem::take(&mut block.stmts) {
        match &mut stmt {
            IrStmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                expand_expr(cond, cx, next, &mut output);
                expand_block(then_block, cx, next);
                if let Some(block) = else_block {
                    expand_block(block, cx, next);
                }
            }
            IrStmt::For { iter, body, span, .. } => {
                expand_expr(iter, cx, next, &mut output);
                expand_block(body, cx, next);
                // A stream can fail at any item, as a call can (native
                // streamed prompts NS-2). The loop then enters its body
                // with an item nothing reads, and this test, the body's
                // first statement, unwinds like the test after a call.
                if crate::native_stream_type(&iter.ty) {
                    debug_assert!(matches!(cx.unwind, super::outage::Unwind::Return), "a `for` statement is never inside a `try` attempt");
                    body.stmts.insert(0, super::outage::test_after(cx, *span));
                }
            }
            IrStmt::While { cond, body, span } => {
                expand_block(body, cx, next);
                let mut checks = Vec::new();
                expand_expr(cond, cx, next, &mut checks);
                if !checks.is_empty() {
                    // Keep condition effects on every iteration, including after continue.
                    let span = *span;
                    let always = IrExpr {
                        kind: IrExprKind::Literal(corvid_ir::IrLiteral::Bool(true)),
                        ty: Type::Bool,
                        span,
                    };
                    let local_id = LocalId(*next);
                    *next += 1;
                    let name = "__corvid_loop_condition".to_owned();
                    checks.push(IrStmt::Let {
                        local_id, name: name.clone(), ty: Type::Bool, span,
                        value: std::mem::replace(cond, always),
                    });
                    checks.push(IrStmt::If {
                        cond: IrExpr { kind: IrExprKind::Local { local_id, name }, ty: Type::Bool, span },
                        then_block: IrBlock { stmts: Vec::new(), span },
                        else_block: Some(IrBlock { stmts: vec![IrStmt::Break { span }], span }),
                        span,
                    });
                    checks.append(&mut body.stmts);
                    body.stmts = checks;
                }
            }
            IrStmt::Let { value, .. }
            | IrStmt::Return {
                value: Some(value), ..
            }
            | IrStmt::Expr { expr: value, .. } => expand_expr(value, cx, next, &mut output),
            // Each is evaluated before the statement acts: an `approve`'s
            // arguments before the approval is asked, a destructured value
            // before its parts are bound.
            IrStmt::Approve { args, span, .. } => {
                expand_operands(args.iter_mut(), cx, next, &mut output);
                // In a library a refused approval is held and unwinds to
                // the host, which reads it as the call's status (LF-1).
                if cx.outages.holds() {
                    let span = *span;
                    output.push(stmt);
                    output.push(super::outage::test_after(cx, span));
                    continue;
                }
            }
            IrStmt::Destructure { value, .. } => expand_expr(value, cx, next, &mut output),
            // A yielded item is handed to the reader, and the body waits
            // until it asks for the next. A reader that lets the stream go
            // resumes the body with a cancellation held (NS-6b), which this
            // test unwinds by ordinary returns.
            IrStmt::Yield { value, span } => {
                let span = *span;
                expand_expr(value, cx, next, &mut output);
                output.push(stmt);
                output.push(super::outage::test_after(cx, span));
                continue;
            }
            IrStmt::Assign { value, path, span, .. } => {
                let span = *span;
                let indices = path.iter_mut().filter_map(|part| match part {
                    corvid_ir::IrPathSeg::Index(index) => Some(index),
                    _ => None,
                });
                expand_operands(indices.chain(std::iter::once(value)), cx, next, &mut output);
                // In a library an assignment's failure is held and unwinds
                // to the host (library failures LF-3c).
                if cx.outages.assignment_can_fail(&stmt) {
                    output.push(stmt);
                    output.push(super::outage::test_after(cx, span));
                    continue;
                }
            }
            // A `parallel:` block's failure is the first failed arm's, which
            // the runtime raises in this agent's own slot at the join (native
            // parallel arms NP-3c), so the block is tested like a failing
            // call. Nothing is hoisted out of its arms: each arm evaluates
            // its own call.
            IrStmt::Parallel { arms, span } if arms.iter().any(|arm| cx.outages.can_fail(&arm.call)) => {
                let span = *span;
                output.push(stmt);
                output.push(super::outage::test_after(cx, span));
                continue;
            }
            _ => {}
        }
        output.push(stmt);
    }
    block.stmts = output;
}

/// Bind each operand of a value grounded by its operands to a name, in
/// order, unless it is already a name or a literal, so evaluation order is
/// unchanged. The lowering reads each grounded operand's sources from its
/// name before the operation consumes it: a builtin method (grounded
/// methods GM-2) and an operator whose result is a grounded number
/// (GM-4a).
fn bind_grounded_operands<'a>(operands: impl Iterator<Item = &'a mut IrExpr>, next: &mut u32, output: &mut Vec<IrStmt>) {
    use IrExprKind::{Literal, Local};
    for operand in operands {
        if matches!(operand.kind, Local { .. } | Literal(_)) {
            continue;
        }
        let local_id = LocalId(*next);
        *next += 1;
        let name = "__corvid_grounded_operand".to_owned();
        let local = IrExpr { kind: Local { local_id, name: name.clone() }, ty: operand.ty.clone(), span: operand.span };
        output.push(IrStmt::Let {
            local_id,
            name,
            ty: operand.ty.clone(),
            span: operand.span,
            value: std::mem::replace(operand, local),
        });
    }
}

pub(super) fn expand_expr(expr: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    use IrExprKind::*;
    let grounded_number = crate::grounded_operator(expr);
    // A call that is not to Corvid code but can fail in a library build (a
    // record built with a refined field, LF-3c; a model call, NL-5) is
    // hoisted like a failing call.
    let call_traps = matches!(expr.kind, Call { .. }) && cx.outages.traps(expr);
    match &mut expr.kind {
        TryPropagate { inner } => {
            expand_expr(inner, cx, next, output);
            expand_binding(expr, cx, next, output);
        }
        Match { scrutinee, arms } => {
            expand_expr(scrutinee, cx, next, output);
            if super::outage::check_failing_arms(arms, &expr.ty, cx) {
                super::outage::hoist_checked_match(expr, cx, next, output);
            }
        }
        UnOp { operand, .. } => {
            expand_expr(operand, cx, next, output);
            if grounded_number {
                bind_grounded_operands(std::iter::once(operand.as_mut()), next, output);
            }
            // An integer operation that can fail is hoisted and tested in a
            // library build (library failures LF-3).
            if cx.outages.traps(expr) {
                super::outage::hoist_checked_call(expr, cx, next, output);
            }
        }
        WrappingUnOp { operand, .. } => {
            expand_expr(operand, cx, next, output);
            if grounded_number {
                bind_grounded_operands(std::iter::once(operand.as_mut()), next, output);
            }
        }
        OptionSome { inner }
        | ResultOk { inner }
        | ResultErr { inner }
        | FieldAccess { target: inner, .. }
        // Dropping a grounded value's sources evaluates the value and
        // nothing else, so what it holds is expanded like any operand.
        | UnwrapGrounded { value: inner }
        | TrustBoundary { inner } => expand_expr(inner, cx, next, output),
        BinOp {
            op: op @ (corvid_ast::BinaryOp::And | corvid_ast::BinaryOp::Or),
            left,
            right,
        } => {
            expand_expr(left, cx, next, output);
            let mut selected = Vec::new();
            expand_expr(right, cx, next, &mut selected);
            if selected.is_empty() {
                return;
            }
            let span = expr.span;
            let local_id = LocalId(*next);
            *next += 1;
            let name = "__corvid_condition".to_owned();
            let local = IrExpr {
                kind: Local {
                    local_id,
                    name: name.clone(),
                },
                ty: Type::Bool,
                span,
            };
            let bind = |value| IrStmt::Let {
                local_id,
                name: name.clone(),
                value,
                ty: Type::Bool,
                span,
            };
            output.push(bind(std::mem::replace(left.as_mut(), local.clone())));
            selected.push(bind(std::mem::replace(right.as_mut(), local.clone())));
            let block = IrBlock {
                stmts: selected,
                span,
            };
            let (then_block, else_block) = if *op == corvid_ast::BinaryOp::And {
                (block, None)
            } else {
                (
                    IrBlock {
                        stmts: Vec::new(),
                        span,
                    },
                    Some(block),
                )
            };
            output.push(IrStmt::If {
                cond: local.clone(),
                then_block,
                else_block,
                span,
            });
            *expr = local;
        }
        BinOp { left, right, .. } => {
            expand_operands([left.as_mut(), right.as_mut()].into_iter(), cx, next, output);
            if grounded_number {
                bind_grounded_operands([left.as_mut(), right.as_mut()].into_iter(), next, output);
            }
            if cx.outages.traps(expr) {
                super::outage::hoist_checked_call(expr, cx, next, output);
            }
        }
        Index { target, index } => {
            expand_operands([target.as_mut(), index.as_mut()].into_iter(), cx, next, output);
            if cx.outages.traps(expr) {
                super::outage::hoist_checked_call(expr, cx, next, output);
            }
        }
        WrappingBinOp { left, right, .. } => {
            expand_operands([left.as_mut(), right.as_mut()].into_iter(), cx, next, output);
            if grounded_number {
                bind_grounded_operands([left.as_mut(), right.as_mut()].into_iter(), next, output);
            }
        }
        Call { kind, args, .. } => {
            let can_fail = cx.outages.call_can_fail(kind) || call_traps;
            expand_operands(args.iter_mut(), cx, next, output);
            super::outage::expand_adversarial(expr, cx, next, output);
            super::outage::choose_route_arm(expr, cx, next, output);
            if can_fail {
                super::outage::hoist_checked_call(expr, cx, next, output);
            }
        }
        // A table operation's database can fail with an outage, so it is
        // hoisted and tested like a failing call.
        TableOp { args, .. } => {
            expand_operands(args.iter_mut(), cx, next, output);
            super::outage::hoist_checked_call(expr, cx, next, output);
        }
        // So can a query's, after its values are computed in order.
        TableQuery { filter, nearest, take, .. } => {
            expand_operands(corvid_ir::table_query_operands_mut(filter, nearest, take).into_iter(), cx, next, output);
            super::outage::hoist_checked_call(expr, cx, next, output);
        }
        List { items: args } => expand_operands(args.iter_mut(), cx, next, output),
        MapLiteral { keys, values } => expand_operands(
            keys.iter_mut().zip(values).flat_map(|(key, value)| [key, value]),
            cx, next, output,
        ),
        BuiltinMethod { receiver, args, .. } => {
            expand_operands(std::iter::once(receiver.as_mut()).chain(args.iter_mut()), cx, next, output);
            if crate::grounded_method_call(&expr.ty, receiver, args) {
                bind_grounded_operands(std::iter::once(receiver.as_mut()).chain(args.iter_mut()), next, output);
            }
            // A Float to Int conversion is hoisted and tested in a library
            // build (library failures LF-3c). A list method with a function
            // is a call of its loop by now (`outage_lift`), tested as any
            // call is.
            if cx.outages.traps(expr) {
                super::outage::hoist_checked_call(expr, cx, next, output);
            }
        }
        TryRetry { .. } => super::outage::expand_try(expr, cx, next, output),
        // Stream fan-out reads its sources to their end, and one can fail
        // at any item, so it is hoisted and tested like a failing call; a
        // stream ordered without sorting is the stream itself.
        StreamSplitBy { stream: inner, .. }
        | StreamMerge { groups: inner, .. }
        | StreamOrderedBy { stream: inner, policy: corvid_ir::StreamMergePolicy::Sorted } => {
            expand_expr(inner, cx, next, output);
            super::outage::hoist_checked_call(expr, cx, next, output);
        }
        StreamOrderedBy { stream: inner, .. } => expand_expr(inner, cx, next, output),
        // A fan-out is hoisted and tested like a failing call: the first
        // failed item's outage is raised in this agent's own slot at the
        // join (native parallel arms NP-4). Its items are bound to a name
        // first, which the fan-out reads without owning; the name's own
        // drop comes after the join. Nothing is hoisted out of the body,
        // which the runtime runs for each item.
        ParallelFor { iterable, limit, .. } => {
            expand_operands([iterable.as_mut(), limit.as_mut()].into_iter(), cx, next, output);
            if !matches!(iterable.kind, Local { .. }) {
                let local_id = LocalId(*next);
                *next += 1;
                let name = "__corvid_fan_out_items".to_owned();
                let local = IrExpr { kind: Local { local_id, name: name.clone() }, ty: iterable.ty.clone(), span: iterable.span };
                output.push(IrStmt::Let {
                    local_id,
                    name,
                    ty: iterable.ty.clone(),
                    span: iterable.span,
                    value: std::mem::replace(iterable.as_mut(), local),
                });
            }
            super::outage::hoist_checked_call(expr, cx, next, output);
        }
        _ => {}
    }
}

// When a later operand introduces a branch, save each earlier operand
// before that branch. Otherwise its calls or reads could execute too late.
fn expand_operands<'a>(
    operands: impl DoubleEndedIterator<Item = &'a mut IrExpr>,
    cx: &Cx,
    next: &mut u32,
    output: &mut Vec<IrStmt>,
) {
    let mut groups = Vec::new();
    for operand in operands.rev() {
        let mut before = Vec::new();
        expand_expr(operand, cx, next, &mut before);
        if !groups.is_empty() {
            let id = LocalId(*next);
            *next += 1;
            let name = "__corvid_operand".to_owned();
            let local = IrExpr {
                kind: IrExprKind::Local {
                    local_id: id,
                    name: name.clone(),
                },
                ty: operand.ty.clone(),
                span: operand.span,
            };
            before.push(IrStmt::Let {
                local_id: id,
                name,
                ty: operand.ty.clone(),
                span: operand.span,
                value: std::mem::replace(operand, local),
            });
        }
        if !before.is_empty() {
            groups.push(before);
        }
    }
    for group in groups.into_iter().rev() {
        output.extend(group);
    }
}

fn expand_binding(value: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    let return_ty = cx.return_ty;
    let IrExprKind::TryPropagate { inner } = &value.kind else {
        return;
    };
    let span = value.span;
    let wrapper_ty = inner.ty.clone();
    let local_id = LocalId(*next);
    *next += 1;
    let name = "__corvid_propagated".to_owned();
    let wrapper = IrExpr {
        kind: IrExprKind::Local {
            local_id,
            name: name.clone(),
        },
        ty: wrapper_ty.clone(),
        span,
    };
    let (failed, failure, success_pattern) = match (&wrapper_ty, return_ty) {
        (Type::Option(_), Type::Option(_)) => {
            let none = |ty| IrExpr {
                kind: IrExprKind::OptionNone,
                ty,
                span,
            };
            let cond = IrExprKind::BinOp {
                op: corvid_ast::BinaryOp::Eq,
                left: Box::new(wrapper.clone()),
                right: Box::new(none(wrapper_ty.clone())),
            };
            (
                cond,
                none(return_ty.clone()),
                IrPattern::Some_ as fn(_) -> _,
            )
        }
        (Type::Result(_, error), Type::Result(_, outer_error)) if error == outer_error => {
            let cond = IrExprKind::BuiltinMethod {
                kind: corvid_types::BuiltinMethodKind::ResultIsErr,
                receiver: Box::new(wrapper.clone()),
                args: vec![],
            };
            let failure = if wrapper_ty == *return_ty {
                wrapper.clone()
            } else {
                let error = project(&wrapper, *error.clone(), IrPattern::Err_, next);
                IrExpr {
                    kind: IrExprKind::ResultErr {
                        inner: Box::new(error),
                    },
                    ty: return_ty.clone(),
                    span,
                }
            };
            (cond, failure, IrPattern::Ok_ as fn(_) -> _)
        }
        _ => return,
    };
    output.push(IrStmt::Let {
        local_id,
        name,
        ty: wrapper_ty,
        value: *inner.clone(),
        span,
    });
    output.push(IrStmt::If {
        cond: IrExpr {
            kind: failed,
            ty: Type::Bool,
            span,
        },
        then_block: IrBlock {
            // `?` leaves the agent from inside any timed attempts around
            // it, so it ends their deadlines first.
            stmts: std::iter::repeat_with(|| super::outage::end_deadline(span))
                .take(cx.open_deadlines)
                .chain(std::iter::once(IrStmt::Return { value: Some(failure), span, status: None }))
                .collect(),
            span,
        },
        else_block: None,
        span,
    });
    *value = project(&wrapper, value.ty.clone(), success_pattern, next);
}

// The branch above has established which constructor is present.
fn project(
    wrapper: &IrExpr,
    ty: Type,
    pattern: fn(Box<IrPattern>) -> IrPattern,
    next: &mut u32,
) -> IrExpr {
    let span = wrapper.span;
    let local_id = LocalId(*next);
    *next += 1;
    let name = "__corvid_payload".to_owned();
    let arm = IrMatchArm {
        pattern: pattern(Box::new(IrPattern::Bind {
            local_id,
            name: name.clone(),
        })),
        guard: None,
        body: IrExpr {
            kind: IrExprKind::Local { local_id, name },
            ty: ty.clone(),
            span,
        },
        span,
    };
    IrExpr {
        kind: IrExprKind::Match {
            scrutinee: Box::new(wrapper.clone()),
            arms: vec![arm],
        },
        ty,
        span,
    }
}
