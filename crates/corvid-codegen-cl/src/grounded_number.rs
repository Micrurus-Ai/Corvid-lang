//! Which uses of a grounded number native code compiles (grounded methods
//! GM-4a).
//!
//! A `Grounded<Int>`, `Grounded<Float>` or `Grounded<Bool>` is a small
//! heap value in native code, so its sources are found from its pointer
//! like any other grounded value's. A plain number is a bare number. Code
//! that took one for the other would read a pointer as a number, so every
//! place a grounded number may appear is listed here, and a program that
//! uses one anywhere else is refused by name: by the native-ability scan,
//! which sends it to the interpreter, and by `compile_to_object`, so
//! lowering never meets a use it does not handle.
//!
//! What is handled: a grounded number made by a tool, a prompt, an agent,
//! an operator, a field read from a grounded record or a method on a
//! grounded value; bound to a name, passed to an agent or a prompt,
//! returned, used in an operator or a method, or read where its sources
//! are dropped; and stored in a record field, a list, an `Option` or a
//! `Result`, and read back out (GM-4c-1).

use corvid_ast::Span;
use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrExternAbi, IrFile, IrPathSeg, IrStmt};
use corvid_types::Type;

/// Whether `ty` is a grounded number or boolean: in native code, a heap
/// value holding the number, with its sources keyed by its pointer.
pub fn grounded_scalar(ty: &Type) -> bool {
    matches!(ty, Type::Grounded(inner) if matches!(**inner, Type::Int | Type::Bool | Type::Float))
}

/// Whether `ty` holds a grounded number somewhere native code does not
/// store one yet. A list item, an `Option` payload and a `Result` payload
/// hold its pointer like any heap value's (GM-4c-1), and so does a record
/// field, which its declaration is asked about. Anything else that
/// mentions one, such as a map, a stream or a function type, is not
/// handled.
fn nests_grounded_number(ty: &Type) -> bool {
    match ty {
        ty if grounded_scalar(ty) => false,
        Type::List(inner) | Type::Option(inner) => nests_grounded_number(inner),
        Type::Result(ok, err) => nests_grounded_number(ok) || nests_grounded_number(err),
        other => other.mentions(&grounded_scalar),
    }
}

/// Whether `ty` is not a grounded number itself but mentions one: what a
/// boundary that takes only the number itself must refuse.
fn holds_grounded_number(ty: &Type) -> bool {
    !grounded_scalar(ty) && ty.mentions(&grounded_scalar)
}

/// Whether the record `ty` names, plain or grounded, declares `field` with
/// a type that mentions a grounded number.
fn field_holds_grounded_number(ir: &IrFile, ty: &Type, field: &str) -> bool {
    let id = match ty {
        Type::Struct(id) => *id,
        Type::ImportedStruct(imported) => imported.def_id,
        _ => return false,
    };
    ir.types
        .iter()
        .find(|declared| declared.id == id)
        .and_then(|declared| declared.fields.iter().find(|declared| declared.name == field))
        .is_some_and(|declared| declared.ty.mentions(&grounded_scalar))
}

/// Whether `expr` is an operator whose result is a grounded number: one
/// with a grounded operand, by the contagion law. The expansion binds its
/// operands to names and the lowering gathers their sources, so both ask
/// this.
pub fn grounded_operator(expr: &IrExpr) -> bool {
    grounded_scalar(&expr.ty)
        && matches!(
            expr.kind,
            IrExprKind::BinOp { .. } | IrExprKind::WrappingBinOp { .. } | IrExprKind::UnOp { .. } | IrExprKind::WrappingUnOp { .. }
        )
}

/// Whether `expr` holds, at any depth, an operation on a grounded value
/// whose operands native code reads from names (a grounded operator, or a
/// built-in method on a grounded value) with an operand that is neither a
/// name nor a literal. In a statement the expansion binds such an operand
/// to a name first; a `match` arm has no statement to bind it in, so an
/// arm that holds one is lifted into an agent of its own, where it is a
/// statement (`outage_lift`).
pub fn needs_bound_operands(expr: &IrExpr) -> bool {
    let mut found = false;
    corvid_ir::for_each_subexpr(expr, &mut |inner| {
        let operands: Vec<&IrExpr> = match &inner.kind {
            IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } if grounded_operator(inner) => vec![left.as_ref(), right.as_ref()],
            IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } if grounded_operator(inner) => vec![operand.as_ref()],
            IrExprKind::BuiltinMethod { receiver, args, .. } if crate::grounded_method_call(&inner.ty, receiver, args) => {
                std::iter::once(receiver.as_ref()).chain(args).collect()
            }
            _ => Vec::new(),
        };
        found |= operands.iter().any(|operand| !matches!(operand.kind, IrExprKind::Local { .. } | IrExprKind::Literal(_)));
    });
    found
}

/// The first use of a grounded number in `ir` that native code does not
/// compile yet, in words a build error can show; `None` when every use is
/// one it handles.
pub fn unsupported_grounded_number_use(ir: &IrFile) -> Option<crate::grounded_use::GroundedUse> {
    for declared in &ir.types {
        let fields = declared.fields.iter().chain(declared.variants.iter().flat_map(|variant| &variant.fields));
        if fields.into_iter().any(|field| nests_grounded_number(&field.ty)) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded number inside a map, a stream or a function in a field of `{}`", declared.name), declared.span, &declared.name));
        }
    }
    for tool in &ir.tools {
        // A tool is given a grounded value in its JSON form, sources
        // included, as on the interpreter (GM-4c-3).
        if tool.params.iter().any(|param| nests_grounded_number(&param.ty)) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded number inside a map, a stream or a function as a parameter of tool `{}`", tool.name), tool.span, &tool.name));
        }
        if holds_grounded_number(&tool.return_ty) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded number inside the `{}` tool `{}` returns", tool.return_ty.display_name(), tool.name), tool.span, &tool.name));
        }
    }
    for prompt in &ir.prompts {
        if prompt.params.iter().any(|param| holds_grounded_number(&param.ty)) || holds_grounded_number(&prompt.return_ty) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded number inside another value in prompt `{}`", prompt.name), prompt.span, &prompt.name));
        }
    }
    for agent in &ir.agents {
        if agent.params.iter().any(|param| nests_grounded_number(&param.ty)) || nests_grounded_number(&agent.return_ty) {
            return Some(crate::grounded_use::GroundedUse::in_agent(format!("a grounded number inside another value in the signature of `{}`", agent.name), agent.span, &agent.name));
        }
        if matches!(agent.extern_abi, Some(IrExternAbi::C)) {
            if agent.params.iter().any(|param| param.ty.mentions(&grounded_scalar)) {
                return Some(crate::grounded_use::GroundedUse::in_agent(format!("a grounded number as a parameter of exported agent `{}`", agent.name), agent.span, &agent.name));
            }
            if holds_grounded_number(&agent.return_ty) {
                return Some(crate::grounded_use::GroundedUse::in_agent(format!("a grounded number inside the value exported agent `{}` returns", agent.name), agent.span, &agent.name));
            }
        }
        let mut found = None;
        corvid_ir::for_each_agent_expr(agent, &mut |expr| {
            if found.is_none() {
                found = unsupported_in_expr(ir, expr).map(|why| (why, expr.span));
            }
        });
        if let Some((found, span)) = found.or_else(|| unsupported_in_block(&agent.body)) {
            return Some(crate::grounded_use::GroundedUse::in_agent(found, span, &agent.name));
        }
    }
    None
}

/// The first statement in `block`, at any depth, native code does not
/// build, with where it is written.
fn unsupported_in_block(block: &IrBlock) -> Option<(String, Span)> {
    block.stmts.iter().find_map(|stmt| {
        unsupported_in_stmt(stmt).map(|why| (why, stmt.span())).or_else(|| match stmt {
            IrStmt::If { then_block, else_block, .. } => {
                unsupported_in_block(then_block).or_else(|| else_block.as_ref().and_then(unsupported_in_block))
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } | IrStmt::Atomic { body, .. } => unsupported_in_block(body),
            _ => None,
        })
    })
}

/// A statement binds, returns or discards a grounded number as it would
/// any heap value. The statements that read their operand as a plain
/// value are named here; the expressions inside them are judged by
/// [`unsupported_in_expr`].
fn unsupported_in_stmt(stmt: &IrStmt) -> Option<String> {
    let condition = |cond: &IrExpr| {
        grounded_scalar(&cond.ty).then(|| "a grounded boolean as a condition whose sources were not dropped".to_owned())
    };
    match stmt {
        IrStmt::Let { ty, .. } if nests_grounded_number(ty) => Some(format!("a grounded number inside `{}`", ty.display_name())),
        IrStmt::Let { .. } | IrStmt::Return { .. } | IrStmt::Expr { .. } | IrStmt::Destructure { .. } => None,
        IrStmt::Yield { value, .. } => grounded_scalar(&value.ty).then(|| "a grounded number yielded to a stream".to_owned()),
        // The blocks inside are judged by [`unsupported_in_block`].
        IrStmt::If { cond, .. } | IrStmt::While { cond, .. } => condition(cond),
        IrStmt::For { .. } | IrStmt::Atomic { .. } => None,
        IrStmt::Parallel { arms, .. } => arms
            .iter()
            .any(|arm| grounded_scalar(&arm.call.ty))
            .then(|| "a grounded number as the result of a `parallel` arm".to_owned()),
        // An approval is shown the number (GM-4c-3).
        IrStmt::Approve { .. } => None,
        IrStmt::Assign { path, op, value, .. } => {
            // A slot of a list chosen by a grounded index is found by the
            // number; any other path through one is not built.
            let indexed_by_one = path.iter().any(|seg| matches!(seg, IrPathSeg::Index(index) if grounded_scalar(&index.ty)))
                && crate::native_indexed_assignment(stmt).is_none();
            // `total += n` on a grounded number is rebound as
            // `total = total + n` (`scalar_compound`).
            if op.is_some() && grounded_scalar(&value.ty) && !crate::native_scalar_compound(stmt) {
                Some("a compound assignment (`+=`) of a grounded number to a plain one".to_owned())
            } else if indexed_by_one {
                Some("a slot chosen by a grounded index assigned to".to_owned())
            } else if !path.is_empty() && grounded_scalar(&value.ty) && op.is_some() {
                Some("a compound assignment (`+=`) of a grounded number into a field or an item".to_owned())
            } else if !path.is_empty() && grounded_scalar(&value.ty) && !(crate::native_record_assignment(stmt) || crate::native_indexed_assignment(stmt).is_some()) {
                Some("a grounded number stored inside another value".to_owned())
            } else {
                // A grounded number assigned into a record's field or a
                // list's item is stored as its pointer, as any heap value
                // is: the slot lets go of what it held and keeps the new
                // value, sources and all (GM-4c-1, widened).
                None
            }
        }
        IrStmt::Break { .. } | IrStmt::Continue { .. } | IrStmt::Pass { .. } | IrStmt::Dup { .. } | IrStmt::Drop { .. } => None,
    }
}

/// One expression: what it is made by when it is a grounded number, and
/// how it uses each grounded number directly inside it.
fn unsupported_in_expr(ir: &IrFile, expr: &IrExpr) -> Option<String> {
    if nests_grounded_number(&expr.ty) {
        return Some(format!("a grounded number inside `{}`", expr.ty.display_name()));
    }
    let takes_one = |operands: &[&IrExpr]| operands.iter().any(|operand| grounded_scalar(&operand.ty));
    // The operands whose sources an operator's result can carry: a
    // grounded number, a grounded text, which is the text itself, and a
    // grounded record, list or other value `==` and `!=` compare
    // structurally, which the comparison borrows.
    let compared = |expr: &IrExpr| match &expr.kind {
        IrExprKind::BinOp { op, .. } | IrExprKind::WrappingBinOp { op, .. } => Some(*op),
        _ => None,
    };
    let carried = |operands: &[&IrExpr]| {
        operands.iter().all(|operand| match &operand.ty {
            Type::Grounded(inner) => {
                grounded_scalar(&operand.ty)
                    || **inner == Type::String
                    || compared(expr).is_some_and(|op| crate::lowering::compares_structurally(op, &operand.ty))
            }
            _ => true,
        })
    };
    let other_operand = || Some("an operator whose result is a grounded number or boolean, on a grounded value other than a number, a boolean or a text".to_owned());
    let mut held_by_another = false;
    match &expr.kind {
        // Where the sources are dropped: the number is read.
        IrExprKind::UnwrapGrounded { .. } => {}
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            if takes_one(&[left, right]) && !grounded_scalar(&expr.ty) {
                return Some("an operator on a grounded number whose result is not a number or boolean".to_owned());
            }
            if grounded_scalar(&expr.ty) && !carried(&[left, right]) {
                return other_operand();
            }
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
            if takes_one(&[operand]) && !grounded_scalar(&expr.ty) {
                return Some("an operator on a grounded number whose result is not a number or boolean".to_owned());
            }
            if grounded_scalar(&expr.ty) && !carried(&[operand]) {
                return other_operand();
            }
        }
        // An agent takes the value itself; a prompt is shown the number;
        // a tool is given its JSON form (GM-4c-3).
        IrExprKind::Call { kind: IrCallKind::Agent { .. } | IrCallKind::Prompt { .. } | IrCallKind::Tool { .. }, .. } => {}
        IrExprKind::Match { arms, .. } => {
            // A grounded number or boolean is read and compared
            // (`result_match::supports_match`).
            if arms.iter().any(|arm| arm.guard.as_ref().is_some_and(|guard| grounded_scalar(&guard.ty))) {
                return Some("a grounded boolean as a condition whose sources were not dropped".to_owned());
            }
        }
        // A method reads the number and its result carries the sources
        // (GM-4b). One whose result is not grounded would drop them
        // unseen, and the checker types no such call.
        // Its JSON form, sources included, is written by the encoder both
        // tiers share, which reads the number out of its heap value.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::JsonEncode, receiver, args }
            if args.is_empty() && grounded_scalar(&receiver.ty) => {}
        IrExprKind::BuiltinMethod { kind, receiver, args } => {
            use corvid_types::BuiltinMethodKind::{ListAppend, ListContains, ListFirst, ListLast, ListLength, ListReverse, ListSlice};
            // A list of grounded numbers is appended to and read
            // (GM-4c-1), asked whether it holds a value, which compares
            // the numbers the items point at, as `==` does, and sliced, a
            // new list holding the same items, each counted once more, and
            // reversed, whose slots change places: an item's sources are
            // kept by its pointer, so they go with it. `sort` would order
            // the pointers, not the numbers, and stays refused.
            let list_of_them = matches!(&receiver.ty, Type::List(item) if item.mentions(&grounded_scalar));
            if list_of_them {
                if !matches!(kind, ListAppend | ListContains | ListFirst | ListLast | ListLength | ListReverse | ListSlice) {
                    return Some("a list method other than `append`, `contains`, `first`, `last`, `length`, `reverse` or `slice` on a list of grounded numbers".to_owned());
                }
            } else if std::iter::once(&**receiver).chain(args).any(|operand| grounded_scalar(&operand.ty))
                && !crate::grounded_method_call(&expr.ty, receiver, args)
            {
                return Some("a built-in method on a grounded number whose result is not grounded".to_owned());
            }
        }
        // Stored as its pointer, like any heap value (GM-4c-1).
        IrExprKind::List { .. }
        | IrExprKind::OptionSome { .. }
        | IrExprKind::ResultOk { .. }
        | IrExprKind::ResultErr { .. }
        | IrExprKind::Call { kind: IrCallKind::StructConstructor { .. } | IrCallKind::EnumConstructor { .. }, .. } => {}
        // A grounded number that chooses which item of a list is read: the
        // number is read and its sources go to the item, after the list's
        // when the list is grounded too.
        IrExprKind::Index { target, index } if grounded_scalar(&index.ty) => {
            let list = match &target.ty {
                Type::Grounded(inner) => inner.as_ref(),
                other => other,
            };
            if !matches!(list, Type::List(item) if !matches!(**item, Type::Grounded(_))) {
                return Some("a grounded index into anything but a list of plain items".to_owned());
            }
        }
        // A field of a grounded record takes the record's sources, after
        // its own when it is a grounded number itself. A field that holds
        // grounded numbers inside another value is not built.
        IrExprKind::FieldAccess { target, field } => {
            if let Type::Grounded(record) = &target.ty {
                if !grounded_scalar(&expr.ty) && field_holds_grounded_number(ir, record, field) {
                    return Some("a value holding grounded numbers read from a field of a grounded record".to_owned());
                }
            }
        }
        _ => corvid_ir::for_each_child_expr(expr, &mut |child| held_by_another |= grounded_scalar(&child.ty)),
    }
    if held_by_another {
        return Some("a grounded number passed to or stored in something other than a name, an agent, a prompt or an operator".to_owned());
    }
    if !grounded_scalar(&expr.ty) {
        return None;
    }
    let made_as_one = match &expr.kind {
        IrExprKind::Local { .. } | IrExprKind::Match { .. } | IrExprKind::TryPropagate { .. } => true,
        // Read out of a list, with one more reference to the same value.
        // Or out of a grounded list, as a new value with its sources.
        IrExprKind::Index { target, .. } => {
            matches!(&target.ty, Type::List(_)) || matches!(&target.ty, Type::Grounded(inner) if matches!(inner.as_ref(), Type::List(_)))
        }
        IrExprKind::Call { kind, .. } => {
            matches!(kind, IrCallKind::Agent { .. } | IrCallKind::Tool { .. } | IrCallKind::Prompt { .. })
        }
        IrExprKind::BuiltinMethod { receiver, args, .. } => crate::grounded_method_call(&expr.ty, receiver, args),
        // Of a grounded record, or a plain record's own grounded field.
        IrExprKind::FieldAccess { .. } => true,
        _ => grounded_operator(expr),
    };
    (!made_as_one).then(|| "a grounded number made by something other than a tool, a prompt, an agent, an operator, a field, a list item or a method on a grounded value".to_owned())
}
