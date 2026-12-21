//! `map`, `filter`, `any`, `all` and `fold` with a function value, on a
//! list of any element native code holds, written out as the loop each
//! one is; and `map_err` on a `Result`, written out as the `match` it is.
//!
//! The body made here becomes an agent the compiler adds to the program
//! (`outage_lift`), so the ownership analysis, the failure expansion and
//! the lowering treat it as any function's: there is no second rule for
//! what a transform retains, releases or does when its function fails.
//! A list of numbers takes the same loop: the runtime's integer helpers it
//! once took were retired when the loop measured as fast.
//!
//! Each loop is a `for` over the list, and a native `for` over a list runs
//! over a snapshot taken before the first item (`corvid_list_snapshot`),
//! as the interpreter's does (`items = list.iter_cloned()`), so a function
//! that adds to the list it is mapping sees the list as it was.
//!
//! `map` to the list's own element type, and `filter`, take that copy
//! themselves (`list.slice(0, list.length())`) and walk it with a `for`
//! that takes no snapshot of its own (`walks_its_own_copy`). `map` writes
//! each answer over its item; `filter` moves each kept item forward and
//! cuts the copy to what it kept (`ListTruncate`). One list is made, as
//! the runtime's integer helpers did, and never grown.
//!
//! A lambda is written into the loop: its parameters are bound to the item
//! (and `fold`'s running value) and its body stands where the call would
//! be, so no call is made per item. The locals it reads from around it are
//! passed to the loop as parameters of their own, under the same names, so
//! the body reads them as it did. Any other function is called through the
//! value passed.

use corvid_ast::{BinaryOp, Span, UnaryOp};
use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrLambdaParam, IrLiteral, IrMatchArm, IrParam, IrPathSeg, IrPattern, IrStmt};
use corvid_resolve::LocalId;
use corvid_types::{BuiltinMethodKind, Type};

// The loop's own locals are numbered high, clear of the locals a lambda
// written into it brings (`resolve` numbers those from zero), and with
// room above them for the locals later passes add (`dup_drop` numbers its
// own from the highest in use).
const BASE: u32 = 1 << 30;
const LIST: LocalId = LocalId(BASE);
const FUNCTION: LocalId = LocalId(BASE + 1);
const START: LocalId = LocalId(BASE + 2);
const ITEM: LocalId = LocalId(BASE + 3);
const RESULT: LocalId = LocalId(BASE + 4);
const INDEX: LocalId = LocalId(BASE + 5);
const VALUE: LocalId = LocalId(BASE + 6);
const ERROR: LocalId = LocalId(BASE + 7);

/// The parameters and body of the function that runs `kind` on a list of
/// `receiver`'s type with a function of `function`'s type, giving
/// `result`; `None` when `kind` is not one of the five, the types are not
/// a list and a function, or native code does not pass that function type.
///
/// The parameters are the list, then `fold`'s starting value, then the
/// function: the order the method's own receiver and arguments come in.
/// `inline` is the lambda passed: its parameters and body, written into the
/// loop in place of the call, and the locals it captures, which become the
/// loop's last parameters.
/// A lambda written into the loop.
pub(crate) struct Inline<'a> {
    pub params: &'a [IrLambdaParam],
    pub body: &'a IrExpr,
    /// The locals the body reads from around it: id, name and type.
    pub captured: &'a [(LocalId, String, Type)],
}

pub(crate) fn written_out(
    kind: BuiltinMethodKind,
    receiver: &Type,
    start: Option<&Type>,
    function: &Type,
    result: &Type,
    inline: Option<Inline<'_>>,
    span: Span,
) -> Option<(Vec<IrParam>, IrBlock)> {
    if kind == BuiltinMethodKind::ResultMapErr {
        return map_err_written_out(receiver, function, result, inline, span);
    }
    let Type::List(element) = receiver else { return None };
    let Type::Function { params: takes, ret, .. } = function else { return None };
    if !crate::native_function_type(function, crate::NativeTypeQuestion::Lowering) {
        return None;
    }
    let local = |id: LocalId, name: &str, ty: &Type| IrExpr { kind: IrExprKind::Local { local_id: id, name: name.to_string() }, ty: ty.clone(), span };
    let param = |id: LocalId, name: &str, ty: &Type| IrParam { name: name.to_string(), local_id: id, ty: ty.clone(), refinement: None, span };
    let inline = inline.filter(|inline| inline.params.len() == takes.len());
    // The function applied to `args`, then `then` built from its value: a
    // lambda written in binds its parameters first; any other is called.
    let applied = |args: Vec<IrExpr>, then: &dyn Fn(IrExpr) -> IrStmt| -> Vec<IrStmt> {
        let (mut stmts, value) = match &inline {
            Some(Inline { params, body, .. }) => {
                let bind = params
                    .iter()
                    .zip(args)
                    .zip(takes.iter())
                    .map(|((param, value), ty)| IrStmt::Let { local_id: param.local_id, name: param.name.clone(), ty: ty.clone(), value, span })
                    .collect();
                (bind, (*body).clone())
            }
            None => (
                Vec::new(),
                IrExpr {
                    kind: IrExprKind::Call { kind: IrCallKind::ClosureLocal { local_id: FUNCTION, signature: function.clone() }, callee_name: "function".to_string(), args },
                    ty: (**ret).clone(),
                    span,
                },
            ),
        };
        stmts.push(then(value));
        stmts
    };
    let empty = |ty: &Type| IrExpr { kind: IrExprKind::List { items: Vec::new() }, ty: ty.clone(), span };
    let truth = |value: bool| IrExpr { kind: IrExprKind::Literal(IrLiteral::Bool(value)), ty: Type::Bool, span };
    let give = |value: IrExpr| IrStmt::Return { value: Some(value), span, status: None };
    let block = |stmts: Vec<IrStmt>| IrBlock { stmts, span };
    let add = |list: &Type, item: IrExpr| IrStmt::Expr {
        expr: IrExpr {
            kind: IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::ListAppend, receiver: Box::new(local(RESULT, "result", list)), args: vec![item] },
            ty: Type::Nothing,
            span,
        },
        span,
    };
    let item = || local(ITEM, "item", element);
    let each = |body: Vec<IrStmt>| IrStmt::For { var_local: ITEM, var_name: "item".to_string(), iter: local(LIST, "list", receiver), body: block(body), walks_its_own_copy: false, span };
    // A loop over `result`, a copy of the list made for it alone, which it
    // walks without a snapshot of its own and writes its answers into.
    let each_in_the_copy = |body: Vec<IrStmt>| IrStmt::For { var_local: ITEM, var_name: "item".to_string(), iter: local(RESULT, "result", receiver), body: block(body), walks_its_own_copy: true, span };
    let int = |value: i64| IrExpr { kind: IrExprKind::Literal(IrLiteral::Int(value)), ty: Type::Int, span };
    let method = |kind: BuiltinMethodKind, args: Vec<IrExpr>, ty: Type| IrExpr { kind: IrExprKind::BuiltinMethod { kind, receiver: Box::new(local(LIST, "list", receiver)), args }, ty, span };
    // `list.slice(0, list.length())`: every item, in a new list.
    let copy = || method(BuiltinMethodKind::ListSlice, vec![int(0), method(BuiltinMethodKind::ListLength, Vec::new(), Type::Int)], receiver.clone());
    let index = || local(INDEX, "index", &Type::Int);
    let write_at = |value: IrExpr| IrStmt::Assign { local_id: RESULT, root_ty: receiver.clone(), name: "result".to_string(), path: vec![IrPathSeg::Index(index())], op: None, value, span };
    let step = || IrStmt::Assign { local_id: INDEX, root_ty: Type::Int, name: "index".to_string(), path: Vec::new(), op: Some(BinaryOp::Add), value: int(1), span };
    let count_from_zero = || IrStmt::Let { local_id: INDEX, name: "index".to_string(), ty: Type::Int, value: int(0), span };
    // `result` cut to its first `index` items, releasing the rest.
    let cut = || IrStmt::Expr {
        expr: IrExpr {
            kind: IrExprKind::BuiltinMethod { kind: BuiltinMethodKind::ListTruncate, receiver: Box::new(local(RESULT, "result", receiver)), args: vec![index()] },
            ty: Type::Nothing,
            span,
        },
        span,
    };
    // The loops that write into their copy. A list of grounded numbers
    // keeps the loops that build a new list: native code runs only
    // `append`, `first`, `last` and `length` on one.
    let in_its_copy = crate::native_list_slice(receiver) && !receiver.mentions(&crate::grounded_scalar);
    let begin = |ty: &Type, value: IrExpr| IrStmt::Let { local_id: RESULT, name: "result".to_string(), ty: ty.clone(), value, span };

    let mut params = vec![param(LIST, "list", receiver)];
    let body = match kind {
        // An answer of the list's own element type is written over the
        // item it came from, in the copy: one list, never grown.
        BuiltinMethodKind::ListMap if result == receiver && in_its_copy => vec![
            begin(result, copy()),
            count_from_zero(),
            each_in_the_copy({
                let mut pass = applied(vec![item()], &|value| write_at(value));
                pass.push(step());
                pass
            }),
            give(local(RESULT, "result", result)),
        ],
        BuiltinMethodKind::ListMap => vec![
            begin(result, empty(result)),
            each(applied(vec![item()], &|value| add(result, value))),
            give(local(RESULT, "result", result)),
        ],
        // Each kept item is moved forward over the copy, to the place the
        // next kept item goes, and the copy is cut to what was kept.
        BuiltinMethodKind::ListFilter if result == receiver && in_its_copy => vec![
            begin(result, copy()),
            count_from_zero(),
            each_in_the_copy(applied(vec![item()], &|kept| IrStmt::If { cond: kept, then_block: block(vec![write_at(item()), step()]), else_block: None, span })),
            cut(),
            give(local(RESULT, "result", result)),
        ],
        BuiltinMethodKind::ListFilter => vec![
            begin(result, empty(result)),
            each(applied(vec![item()], &|kept| IrStmt::If { cond: kept, then_block: block(vec![add(result, item())]), else_block: None, span })),
            give(local(RESULT, "result", result)),
        ],
        BuiltinMethodKind::ListAny => vec![
            each(applied(vec![item()], &|found| IrStmt::If { cond: found, then_block: block(vec![give(truth(true))]), else_block: None, span })),
            give(truth(false)),
        ],
        BuiltinMethodKind::ListAll => vec![
            each(applied(vec![item()], &|held| {
                let refused = IrExpr { kind: IrExprKind::UnOp { op: UnaryOp::Not, operand: Box::new(held) }, ty: Type::Bool, span };
                IrStmt::If { cond: refused, then_block: block(vec![give(truth(false))]), else_block: None, span }
            })),
            give(truth(true)),
        ],
        BuiltinMethodKind::ListFold => {
            let start = start?;
            params.push(param(START, "start", start));
            vec![
                begin(result, local(START, "start", start)),
                each(applied(vec![local(RESULT, "result", result), item()], &|next| begin(result, next))),
                give(local(RESULT, "result", result)),
            ]
        }
        _ => return None,
    };
    params.push(param(FUNCTION, "function", function));
    if let Some(inline) = &inline {
        params.extend(inline.captured.iter().map(|(id, name, ty)| param(*id, name, ty)));
    }
    Some((params, block(body)))
}

/// `result.map_err(f)` written out as the `match` it is: an `Ok` passes
/// through, re-wrapped in the answer's type, and an `Err`'s error is given
/// to the function, whose answer is the new error. A lambda's parameter is
/// bound by the `Err` pattern itself and its body is the arm's, so no call
/// is made; any other function is called through the value passed.
fn map_err_written_out(receiver: &Type, function: &Type, result: &Type, inline: Option<Inline<'_>>, span: Span) -> Option<(Vec<IrParam>, IrBlock)> {
    let Type::Result(ok, err) = receiver else { return None };
    if !matches!(result, Type::Result(_, _)) {
        return None;
    }
    let Type::Function { params: takes, ret, .. } = function else { return None };
    if takes.len() != 1 || !crate::native_function_type(function, crate::NativeTypeQuestion::Lowering) {
        return None;
    }
    let local = |id: LocalId, name: &str, ty: &Type| IrExpr { kind: IrExprKind::Local { local_id: id, name: name.to_string() }, ty: ty.clone(), span };
    let param = |id: LocalId, name: &str, ty: &Type| IrParam { name: name.to_string(), local_id: id, ty: ty.clone(), refinement: None, span };
    let inline = inline.filter(|inline| inline.params.len() == 1);
    let (error_pattern, new_error) = match &inline {
        Some(Inline { params, body, .. }) => (
            IrPattern::Bind { local_id: params[0].local_id, name: params[0].name.clone() },
            (*body).clone(),
        ),
        None => (
            IrPattern::Bind { local_id: ERROR, name: "error".to_string() },
            IrExpr {
                kind: IrExprKind::Call {
                    kind: IrCallKind::ClosureLocal { local_id: FUNCTION, signature: function.clone() },
                    callee_name: "function".to_string(),
                    args: vec![local(ERROR, "error", err)],
                },
                ty: (**ret).clone(),
                span,
            },
        ),
    };
    let arms = vec![
        IrMatchArm {
            pattern: IrPattern::Ok_(Box::new(IrPattern::Bind { local_id: VALUE, name: "value".to_string() })),
            guard: None,
            body: IrExpr { kind: IrExprKind::ResultOk { inner: Box::new(local(VALUE, "value", ok)) }, ty: result.clone(), span },
            span,
        },
        IrMatchArm {
            pattern: IrPattern::Err_(Box::new(error_pattern)),
            guard: None,
            body: IrExpr { kind: IrExprKind::ResultErr { inner: Box::new(new_error) }, ty: result.clone(), span },
            span,
        },
    ];
    let answer = IrExpr { kind: IrExprKind::Match { scrutinee: Box::new(local(LIST, "result", receiver)), arms }, ty: result.clone(), span };
    let mut params = vec![param(LIST, "result", receiver), param(FUNCTION, "function", function)];
    if let Some(inline) = &inline {
        params.extend(inline.captured.iter().map(|(id, name, ty)| param(*id, name, ty)));
    }
    Some((params, IrBlock { stmts: vec![IrStmt::Return { value: Some(answer), span, status: None }], span }))
}

/// Whether `stmt` is a loop this module wrote with a lambda written into
/// it, so each pass runs the lambda's body where a call to it would have
/// been. A calc rule's budget counts a round there, as it counts the call
/// (`rule_rounds`). The loop's item is numbered here alone, and a pass that
/// calls the function passed reaches it through [`FUNCTION`].
pub(crate) fn writes_a_lambda_in(stmt: &IrStmt) -> bool {
    let IrStmt::For { var_local, body, .. } = stmt else { return false };
    if *var_local != ITEM {
        return false;
    }
    let mut calls_the_function = false;
    for stmt in &body.stmts {
        corvid_ir::for_each_stmt_expr(stmt, &mut |expr| {
            if let IrExprKind::Call { kind: IrCallKind::ClosureLocal { local_id, .. }, .. } = &expr.kind {
                calls_the_function |= *local_id == FUNCTION;
            }
        });
    }
    !calls_the_function
}
