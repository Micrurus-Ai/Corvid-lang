//! `map`, `filter`, `any`, `all` and `fold` with a function value, on a
//! list of any element native code holds, written out as the loop each
//! one is.
//!
//! The body made here becomes an agent the compiler adds to the program
//! (`outage_lift`), so the ownership analysis, the failure expansion and
//! the lowering treat it as any function's: there is no second rule for
//! what a transform retains, releases or does when its function fails.
//! The runtime's integer helpers (`corvid_list_map_int` and the rest)
//! stay for a list of numbers with an integer function.
//!
//! Each loop runs over a copy of the list taken before the first call, as
//! the interpreter's does (`items = list.iter_cloned()`), so a function
//! that adds to the list it is mapping sees the list as it was.

use corvid_ast::{BinaryOp, Span, UnaryOp};
use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrLiteral, IrParam, IrStmt};
use corvid_resolve::LocalId;
use corvid_types::{BuiltinMethodKind, Type};

const LIST: LocalId = LocalId(0);
const FUNCTION: LocalId = LocalId(1);
const START: LocalId = LocalId(2);
const ITEMS: LocalId = LocalId(3);
const ITEM: LocalId = LocalId(4);
const RESULT: LocalId = LocalId(5);

/// The parameters and body of the function that runs `kind` on a list of
/// `receiver`'s type with a function of `function`'s type, giving
/// `result`; `None` when `kind` is not one of the five, the types are not
/// a list and a function, or native code does not pass that function type.
///
/// The parameters are the list, then `fold`'s starting value, then the
/// function: the order the method's own receiver and arguments come in.
pub(crate) fn written_out(kind: BuiltinMethodKind, receiver: &Type, start: Option<&Type>, function: &Type, result: &Type, span: Span) -> Option<(Vec<IrParam>, IrBlock)> {
    let Type::List(element) = receiver else { return None };
    let Type::Function { ret, .. } = function else { return None };
    if !crate::native_function_type(function, crate::NativeTypeQuestion::Lowering) {
        return None;
    }
    let local = |id: LocalId, name: &str, ty: &Type| IrExpr { kind: IrExprKind::Local { local_id: id, name: name.to_string() }, ty: ty.clone(), span };
    let param = |id: LocalId, name: &str, ty: &Type| IrParam { name: name.to_string(), local_id: id, ty: ty.clone(), refinement: None, span };
    let call = |args: Vec<IrExpr>| IrExpr {
        kind: IrExprKind::Call { kind: IrCallKind::ClosureLocal { local_id: FUNCTION, signature: function.clone() }, callee_name: "function".to_string(), args },
        ty: (**ret).clone(),
        span,
    };
    let empty = |ty: &Type| IrExpr { kind: IrExprKind::List { items: Vec::new() }, ty: ty.clone(), span };
    let truth = |value: bool| IrExpr { kind: IrExprKind::Literal(IrLiteral::Bool(value)), ty: Type::Bool, span };
    let give = |value: IrExpr| IrStmt::Return { value: Some(value), span };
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
    let each = |body: Vec<IrStmt>| IrStmt::For { var_local: ITEM, var_name: "item".to_string(), iter: local(ITEMS, "items", receiver), body: block(body), span };
    let copy = IrStmt::Let {
        local_id: ITEMS,
        name: "items".to_string(),
        ty: receiver.clone(),
        value: IrExpr {
            kind: IrExprKind::BinOp { op: BinaryOp::Add, left: Box::new(local(LIST, "list", receiver)), right: Box::new(empty(receiver)) },
            ty: receiver.clone(),
            span,
        },
        span,
    };
    let begin = |ty: &Type, value: IrExpr| IrStmt::Let { local_id: RESULT, name: "result".to_string(), ty: ty.clone(), value, span };

    let mut params = vec![param(LIST, "list", receiver)];
    let body = match kind {
        BuiltinMethodKind::ListMap => vec![copy, begin(result, empty(result)), each(vec![add(result, call(vec![item()]))]), give(local(RESULT, "result", result))],
        BuiltinMethodKind::ListFilter => vec![
            copy,
            begin(result, empty(result)),
            each(vec![IrStmt::If { cond: call(vec![item()]), then_block: block(vec![add(result, item())]), else_block: None, span }]),
            give(local(RESULT, "result", result)),
        ],
        BuiltinMethodKind::ListAny => vec![
            copy,
            each(vec![IrStmt::If { cond: call(vec![item()]), then_block: block(vec![give(truth(true))]), else_block: None, span }]),
            give(truth(false)),
        ],
        BuiltinMethodKind::ListAll => {
            let refused = IrExpr { kind: IrExprKind::UnOp { op: UnaryOp::Not, operand: Box::new(call(vec![item()])) }, ty: Type::Bool, span };
            vec![copy, each(vec![IrStmt::If { cond: refused, then_block: block(vec![give(truth(false))]), else_block: None, span }]), give(truth(true))]
        }
        BuiltinMethodKind::ListFold => {
            let start = start?;
            params.push(param(START, "start", start));
            vec![
                copy,
                begin(result, local(START, "start", start)),
                each(vec![begin(result, call(vec![local(RESULT, "result", result), item()]))]),
                give(local(RESULT, "result", result)),
            ]
        }
        _ => return None,
    };
    params.push(param(FUNCTION, "function", function));
    Some((params, block(body)))
}
