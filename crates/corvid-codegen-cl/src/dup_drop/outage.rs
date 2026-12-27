//! Outage unwinding as ordinary control flow (recoverable failures TE-3).
//!
//! A call that can raise an outage is hoisted into its own statement and
//! followed by a test of the pending slot. Out of a `try`, the test
//! returns from the agent; inside one, it retries the body or leaves the
//! `try` for its fallback. Both are a plain `return`, `continue` or
//! `break`, so the ownership pass that runs next releases whatever is
//! live on that path, exactly as it does for `?`.
//!
//! `try E retry N else F` becomes, with `T` the type of `E`:
//!
//! ```text
//! value: T = <no value>        # zero bits, never read
//! left: Int = N
//! failed = false
//! value_failed = false         # an attempt gave Err or None
//! while true:
//!     left = left - 1
//!     <E's statements; after each failing call:
//!         if outage: (if left > 0: clear; continue) failed = true; break>
//!     value = E
//!     <Result or Option body with retries:
//!         if left > 0 and value is Err or None: value_failed = true; continue>
//!     break
//! if failed:
//!     if value_failed: clear          # the last Err or None stands
//!     else: clear; value = F           # or, with no `else`, unwind on
//! ```
//!
//! That is the interpreter's rule: an outage, an `Err` and a `None` each
//! earn another attempt; anything else stops the program at once.

use super::propagation::{expand_expr, Cx};
use corvid_ast::{BinaryOp, Span};
use corvid_ir::{IrBlock, IrExpr, IrExprKind, IrLiteral, IrOutage, IrStmt};
use corvid_resolve::LocalId;
use corvid_types::Type;

/// Where an outage found by a test goes.
#[derive(Clone, Copy)]
pub(crate) enum Unwind {
    /// Out of the agent, by `return`.
    Return,
    /// To the enclosing `try`'s loop; `timed` when its attempts run
    /// under a deadline, which every way out of an attempt ends.
    Try { left: LocalId, failed: LocalId, timed: bool, depth: LocalId },
}

fn local(id: LocalId, name: &str, ty: Type, span: Span) -> IrExpr {
    IrExpr { kind: IrExprKind::Local { local_id: id, name: name.to_owned() }, ty, span }
}

fn literal(value: IrLiteral, ty: Type, span: Span) -> IrExpr {
    IrExpr { kind: IrExprKind::Literal(value), ty, span }
}

fn outage(part: IrOutage, ty: Type, span: Span) -> IrExpr {
    IrExpr { kind: IrExprKind::Outage(part), ty, span }
}

fn binop(op: BinaryOp, left: IrExpr, right: IrExpr, ty: Type, span: Span) -> IrExpr {
    IrExpr { kind: IrExprKind::BinOp { op, left: Box::new(left), right: Box::new(right) }, ty, span }
}

fn fresh(next: &mut u32) -> LocalId {
    let id = LocalId(*next);
    *next += 1;
    id
}

fn let_(id: LocalId, name: &str, ty: Type, value: IrExpr, span: Span) -> IrStmt {
    IrStmt::Let { local_id: id, name: name.to_owned(), ty, value, span }
}

/// Rebinding a local is a `let` of the same local, as the front end
/// lowers `x = v`.
fn assign(id: LocalId, name: &str, ty: Type, value: IrExpr, span: Span) -> IrStmt {
    let_(id, name, ty, value, span)
}

fn if_(cond: IrExpr, then: Vec<IrStmt>, otherwise: Option<Vec<IrStmt>>, span: Span) -> IrStmt {
    IrStmt::If {
        cond,
        then_block: IrBlock { stmts: then, span },
        else_block: otherwise.map(|stmts| IrBlock { stmts, span }),
        span,
    }
}

/// Forget the held outage. `by_fallback` when the `try`'s `else` answers
/// in its place, which a question nobody recorded says on standard error.
fn clear(by_fallback: bool, span: Span) -> IrStmt {
    IrStmt::Expr { expr: outage(IrOutage::Clear { by_fallback }, Type::Bool, span), span }
}

/// The test after a call that can fail, sending an outage to `cx.unwind`.
fn test(cx: &Cx, span: Span) -> IrStmt {
    let pending = outage(IrOutage::Pending, Type::Bool, span);
    let leave = match cx.unwind {
        Unwind::Return => {
            let value = match cx.return_ty {
                Type::Nothing => None,
                ty => Some(outage(IrOutage::Unwind, ty.clone(), span)),
            };
            vec![IrStmt::Return { value, span, status: None }]
        }
        Unwind::Try { left, failed, timed, depth } => {
            let more = binop(
                BinaryOp::Gt,
                local(left, "__corvid_try_left", Type::Int, span),
                literal(IrLiteral::Int(0), Type::Int, span),
                Type::Bool,
                span,
            );
            // Retry: forget the outage and start the next attempt.
            // Give up: note it for after the loop and leave.
            let retry = leave_attempt(timed, IrStmt::Continue { span }, vec![clear(false, span)], span);
            let failed = assign(failed, "__corvid_try_failed", Type::Bool, literal(IrLiteral::Bool(true), Type::Bool, span), span);
            let mut catch = vec![if_(more, retry, None, span)];
            catch.extend(leave_attempt(timed, IrStmt::Break { span }, vec![failed], span));
            // A timeout of a deadline set outside this `try` is not its to
            // catch: leave the attempt with the outage held, and the test
            // after the loop passes it on.
            let ours = IrExpr {
                kind: IrExprKind::Outage(IrOutage::PendingFor(Box::new(local(depth, "__corvid_try_depth", Type::Int, span)))),
                ty: Type::Bool,
                span,
            };
            let mut leave = vec![if_(ours, catch, None, span)];
            leave.extend(leave_attempt(timed, IrStmt::Break { span }, Vec::new(), span));
            leave
        }
    };
    if_(pending, leave, None, span)
}

/// The test after a statement that can fail as a whole, such as a
/// `parallel:` block, sending an outage to `cx.unwind`.
pub(super) fn test_after(cx: &Cx, span: Span) -> IrStmt {
    test(cx, span)
}

/// End the innermost attempt's deadline.
pub(super) fn end_deadline(span: Span) -> IrStmt {
    IrStmt::Expr { expr: outage(IrOutage::DeadlineEnd, Type::Nothing, span), span }
}

/// `before`, then the attempt's deadline ended when it has one, then
/// `exit` (a `continue` or `break` out of the attempt).
fn leave_attempt(timed: bool, exit: IrStmt, mut before: Vec<IrStmt>, span: Span) -> Vec<IrStmt> {
    if timed {
        before.push(end_deadline(span));
    }
    before.push(exit);
    before
}

/// Hoist the call `expr`, whose arguments are already expanded, into its
/// own statement followed by the test, and leave its result in `expr`.
pub(super) fn hoist_checked_call(expr: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    let span = expr.span;
    let ty = expr.ty.clone();
    let call = IrExpr { kind: IrExprKind::Outage(IrOutage::Checked(Box::new(expr.clone()))), ty: ty.clone(), span };
    if ty == Type::Nothing {
        output.push(IrStmt::Expr { expr: call, span });
        output.push(test(cx, span));
        *expr = literal(IrLiteral::Nothing, Type::Nothing, span);
        return;
    }
    let id = fresh(next);
    output.push(let_(id, "__corvid_outcome", ty.clone(), call, span));
    output.push(test(cx, span));
    *expr = local(id, "__corvid_outcome", ty, span);
}

/// Mark each `match` arm body or guard that is a call that can fail as
/// checked (failing ones were lifted into such calls by `outage_lift`),
/// returning whether any was. The `match` is then tested after it.
///
/// An outage in a guard leaves it `false`, and the `match` would go on to
/// later arms. So every arm after the first failing guard is guarded by
/// "no outage is pending" as well, and a last arm yields the unwind
/// value: once a guard fails, no later guard or body runs.
pub(super) fn check_failing_arms(arms: &mut Vec<corvid_ir::IrMatchArm>, ty: &Type, cx: &Cx) -> bool {
    let fails = |expr: &IrExpr| matches!(&expr.kind, IrExprKind::Call { kind, .. } if cx.outages.call_can_fail(kind));
    let checked = |expr: &mut IrExpr| {
        let span = expr.span;
        let ty = expr.ty.clone();
        let call = std::mem::replace(expr, literal(IrLiteral::Nothing, Type::Nothing, span));
        *expr = IrExpr { kind: IrExprKind::Outage(IrOutage::Checked(Box::new(call))), ty, span };
    };
    let mut any = false;
    let mut first_failing_guard = None;
    for (index, arm) in arms.iter_mut().enumerate() {
        if let Some(guard) = &mut arm.guard {
            if fails(guard) {
                checked(guard);
                any = true;
                first_failing_guard.get_or_insert(index);
            }
        }
        if fails(&arm.body) {
            checked(&mut arm.body);
            any = true;
        }
    }
    if let Some(first) = first_failing_guard {
        let span = arms[first].span;
        let no_outage = || IrExpr {
            kind: IrExprKind::UnOp {
                op: corvid_ast::UnaryOp::Not,
                operand: Box::new(outage(IrOutage::Pending, Type::Bool, span)),
            },
            ty: Type::Bool,
            span,
        };
        for arm in arms.iter_mut().skip(first + 1) {
            arm.guard = Some(match arm.guard.take() {
                Some(guard) => binop(BinaryOp::And, no_outage(), guard, Type::Bool, span),
                None => no_outage(),
            });
        }
        arms.push(corvid_ir::IrMatchArm {
            pattern: corvid_ir::IrPattern::Wildcard,
            guard: None,
            body: outage(IrOutage::Unwind, ty.clone(), span),
            span,
        });
    }
    any
}

/// Hoist a `match` with checked arms into its own statement followed by
/// the test, leaving its value in `expr`.
pub(super) fn hoist_checked_match(expr: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    let span = expr.span;
    let ty = expr.ty.clone();
    let matched = std::mem::replace(expr, literal(IrLiteral::Nothing, Type::Nothing, span));
    if ty == Type::Nothing {
        output.push(IrStmt::Expr { expr: matched, span });
        output.push(test(cx, span));
        return;
    }
    let id = fresh(next);
    output.push(let_(id, "__corvid_matched", ty.clone(), matched, span));
    output.push(test(cx, span));
    *expr = local(id, "__corvid_matched", ty, span);
}

/// Expand `try ... [retry N] [else F]` into the loop above when native
/// code catches its outages exactly. A `try` it cannot catch exactly, or
/// one with a `timeout`, is left for native lowering to refuse by name.
pub(super) fn expand_try(expr: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    let IrExprKind::TryRetry { body, attempts, timeout_ms, fallback, failure, .. } = &expr.kind else {
        return;
    };
    let failure = *failure;
    let catches = fallback.is_some() || timeout_ms.is_some() || cx.outages.can_fail(body);
    if !catches || cx.outages.try_refusal(body).is_some() {
        // Retry without outages keeps its own lowering; the rest is refused.
        return;
    }
    let timeout_ms = *timeout_ms;
    let span = expr.span;
    let ty = expr.ty.clone();
    let attempts = (*attempts).max(1);
    let retries_values = attempts > 1 && matches!(body.ty, Type::Result(_, _) | Type::Option(_));
    let mut body = (**body).clone();
    let fallback = fallback.as_deref().cloned();

    let value = fresh(next);
    let left = fresh(next);
    let failed = fresh(next);
    let value_failed = fresh(next);
    let bool_lit = |b| literal(IrLiteral::Bool(b), Type::Bool, span);
    output.push(let_(value, "__corvid_try_value", ty.clone(), outage(IrOutage::Unwind, ty.clone(), span), span));
    output.push(let_(left, "__corvid_try_left", Type::Int, literal(IrLiteral::Int(attempts as i64), Type::Int, span), span));
    output.push(let_(failed, "__corvid_try_failed", Type::Bool, bool_lit(false), span));
    output.push(let_(value_failed, "__corvid_try_value_failed", Type::Bool, bool_lit(false), span));

    let timed = timeout_ms.is_some();
    // Which deadlines are this `try`'s own: those set from here on.
    let depth = fresh(next);
    output.push(let_(depth, "__corvid_try_depth", Type::Int, outage(IrOutage::DeadlineDepth, Type::Int, span), span));
    let inner = Cx {
        return_ty: cx.return_ty,
        outages: cx.outages,
        unwind: Unwind::Try { left, failed, timed, depth },
        open_deadlines: cx.open_deadlines + usize::from(timed),
    };
    let left_local = || local(left, "__corvid_try_left", Type::Int, span);
    let mut attempt = vec![assign(
        left,
        "__corvid_try_left",
        Type::Int,
        binop(BinaryOp::Sub, left_local(), literal(IrLiteral::Int(1), Type::Int, span), Type::Int, span),
        span,
    )];
    // Each attempt has its own deadline, as each attempt on the
    // interpreter has its own `tokio::time::timeout`.
    if let Some(milliseconds) = timeout_ms {
        attempt.push(IrStmt::Expr { expr: outage(IrOutage::DeadlineBegin(milliseconds), Type::Nothing, span), span });
    }
    expand_expr(&mut body, &inner, next, &mut attempt);
    attempt.push(assign(value, "__corvid_try_value", ty.clone(), body, span));
    if retries_values {
        let value_local = local(value, "__corvid_try_value", ty.clone(), span);
        let unsuccessful = match &ty {
            Type::Result(_, _) => IrExpr {
                kind: IrExprKind::BuiltinMethod {
                    kind: corvid_types::BuiltinMethodKind::ResultIsErr,
                    receiver: Box::new(value_local),
                    args: Vec::new(),
                },
                ty: Type::Bool,
                span,
            },
            _ => binop(
                BinaryOp::Eq,
                value_local,
                IrExpr { kind: IrExprKind::OptionNone, ty: ty.clone(), span },
                Type::Bool,
                span,
            ),
        };
        let more = binop(BinaryOp::Gt, left_local(), literal(IrLiteral::Int(0), Type::Int, span), Type::Bool, span);
        attempt.push(if_(
            binop(BinaryOp::And, more, unsuccessful, Type::Bool, span),
            leave_attempt(
                timed,
                IrStmt::Continue { span },
                vec![assign(value_failed, "__corvid_try_value_failed", Type::Bool, bool_lit(true), span)],
                span,
            ),
            None,
            span,
        ));
    }
    if timed {
        attempt.push(end_deadline(span));
    }
    attempt.push(IrStmt::Break { span });
    output.push(IrStmt::While { cond: bool_lit(true), body: IrBlock { stmts: attempt, span }, span });

    // After the loop: an outage left `failed` set and the slot held.
    let failed_local = local(failed, "__corvid_try_failed", Type::Bool, span);
    let value_failed_local = local(value_failed, "__corvid_try_value_failed", Type::Bool, span);
    let on_outage = match fallback {
        Some(mut fallback) => {
            let mut stmts = Vec::new();
            // `else failure -> ...`: read the held outage's `Failure`
            // before the slot is cleared, when the fallback reads it.
            if let Some(failure) = failure.filter(|local| super::expr_reads_local(&fallback, *local)) {
                let record = Type::Struct(corvid_types::FAILURE_TYPE_ID);
                stmts.push(let_(failure, "failure", record.clone(), outage(IrOutage::Failure, record, span), span));
            }
            stmts.push(clear(true, span));
            expand_expr(&mut fallback, cx, next, &mut stmts);
            stmts.push(assign(value, "__corvid_try_value", ty.clone(), fallback, span));
            stmts
        }
        // No `else`: the outage goes on to whatever encloses this `try`.
        None => vec![test(cx, span)],
    };
    output.push(if_(
        failed_local,
        vec![if_(value_failed_local, vec![clear(false, span)], Some(on_outage), span)],
        None,
        span,
    ));
    // An outage this `try` did not own goes on to whatever encloses it.
    output.push(test(cx, span));
    *expr = local(value, "__corvid_try_value", ty, span);
}

/// A call to an `adversarial:` prompt becomes its pipeline (native prompt
/// clauses NC-8): the proposer is called with the call's arguments, the
/// challenger with the proposal, and the call itself becomes the
/// adjudicator's, with the proposal and the challenge, marked with the
/// prompt it adjudicates for so the runtime records its answer as that
/// prompt's verdict. The three are ordinary prompt calls, so the first two
/// are expanded like any statements (a failure unwinds like any failing
/// call) and the ownership pass, which runs after, treats all three like
/// any call. The interpreter makes the same three calls in this order.
pub(super) fn expand_adversarial(expr: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    let IrExprKind::Call { kind: corvid_ir::IrCallKind::Prompt { def_id, adversarial_of, .. }, args, callee_name } = &mut expr.kind else { return };
    if adversarial_of.is_some() {
        return;
    }
    let Some(stages) = cx.outages.adversarial.get(def_id) else { return };
    let span = expr.span;
    let prompt_call = |stage: &crate::outage_plan::AdversarialStage, args: Vec<IrExpr>| IrExpr {
        kind: IrExprKind::Call {
            kind: corvid_ir::IrCallKind::Prompt { def_id: stage.def_id, route_arm: None, adversarial_of: None },
            callee_name: stage.name.clone(),
            args,
        },
        ty: stage.return_ty.clone(),
        span,
    };
    let proposed = fresh(next);
    let challenge = fresh(next);
    let proposed_local = || local(proposed, "__corvid_adversarial_proposed", stages.proposer.return_ty.clone(), span);
    let challenge_local = || local(challenge, "__corvid_adversarial_challenge", stages.challenger.return_ty.clone(), span);
    let mut pipeline = IrBlock {
        stmts: vec![
            let_(proposed, "__corvid_adversarial_proposed", stages.proposer.return_ty.clone(), prompt_call(&stages.proposer, std::mem::take(args)), span),
            let_(challenge, "__corvid_adversarial_challenge", stages.challenger.return_ty.clone(), prompt_call(&stages.challenger, vec![proposed_local()]), span),
        ],
        span,
    };
    super::propagation::expand_block(&mut pipeline, cx, next);
    output.extend(pipeline.stmts);
    *def_id = stages.adjudicator.def_id;
    *adversarial_of = Some(stages.prompt.clone());
    *callee_name = stages.adjudicator.name.clone();
    *args = vec![proposed_local(), challenge_local()];
}

/// Before a call to a prompt whose route has guards (native prompt routes
/// GR-1): bind its arguments to locals, call each arm's lifted guard with
/// them in order, and assign the arm that held (a `_` arm ends the chain;
/// -1 when none held) to a local the call carries as `route_arm`. The
/// ownership pass runs after this, so it treats the guard calls like any,
/// and the chain is expanded like any statements, so a guard that can fail
/// unwinds like any failing call.
pub(super) fn choose_route_arm(expr: &mut IrExpr, cx: &Cx, next: &mut u32, output: &mut Vec<IrStmt>) {
    let IrExprKind::Call { kind: corvid_ir::IrCallKind::Prompt { def_id, route_arm, .. }, args, .. } = &mut expr.kind else { return };
    if route_arm.is_some() {
        return;
    }
    let Some(arms) = cx.outages.routes.get(def_id) else { return };
    let span = expr.span;
    for arg in args.iter_mut() {
        if matches!(arg.kind, IrExprKind::Local { .. }) {
            continue;
        }
        let id = fresh(next);
        let ty = arg.ty.clone();
        let value = std::mem::replace(arg, local(id, "__corvid_route_argument", ty.clone(), span));
        output.push(let_(id, "__corvid_route_argument", ty, value, span));
    }
    let arm_id = fresh(next);
    let arm_name = "__corvid_route_arm";
    output.push(let_(arm_id, arm_name, Type::Int, literal(IrLiteral::Int(-1), Type::Int, span), span));
    let mut chain: Option<Vec<IrStmt>> = None;
    for (index, arm) in arms.iter().enumerate().rev() {
        let chosen = assign(arm_id, arm_name, Type::Int, literal(IrLiteral::Int(index as i64), Type::Int, span), span);
        chain = Some(match arm {
            None => vec![chosen],
            Some((guard_id, guard_name)) => {
                let call = IrExpr {
                    kind: IrExprKind::Call {
                        kind: corvid_ir::IrCallKind::Agent { def_id: *guard_id },
                        callee_name: guard_name.clone(),
                        args: args.clone(),
                    },
                    ty: Type::Bool,
                    span,
                };
                vec![if_(call, vec![chosen], chain.take(), span)]
            }
        });
    }
    // The chain goes through the expansion like any statements, so a guard
    // that can fail (it calls a tool or a prompt) is hoisted and tested,
    // and unwinds like any failing call (native prompt routes GR-2).
    let mut chosen = IrBlock { stmts: chain.unwrap_or_default(), span };
    super::propagation::expand_block(&mut chosen, cx, next);
    output.extend(chosen.stmts);
    *route_arm = Some(arm_id);
}
