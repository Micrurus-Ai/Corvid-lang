//! Which uses of a grounded `Option` native code compiles (native grounded
//! option GO-1; see `docs/proposals/native-grounded-option.md`).
//!
//! Native code keeps a grounded value's sources against its address, and a
//! plain `None` is a null pointer with no address. So a
//! `Grounded<Option<T>>` is always a small heap value holding the plain
//! `Option<T>`: "not found, according to this source" keeps its sources as
//! "found" does. Its layout is the wrapper a `Some` of `Option<Option<T>>`
//! already has, so its type information, destructor and trace are that
//! wrapper's.
//!
//! A plain `Option<T>` is unchanged. Code that took one for the other
//! would read the holder as the option, so every place a grounded `Option`
//! may appear is listed here, and a program that uses one anywhere else is
//! refused by name: by the native-ability scan, which sends it to the
//! interpreter, and by `compile_to_object`, so lowering never meets a use
//! it does not handle.
//!
//! What is handled: a grounded `Option` made by reading a field of a
//! grounded record, an item of a grounded list, a method on a grounded
//! value, or a call of an agent or a prompt; bound to a name, passed to
//! an agent, returned, matched on, chosen by a `match` arm, written as
//! JSON, or read where its sources are dropped. A method on one, a tool
//! that returns one, a prompt or a tool that is given one, and one stored
//! inside another value are the next slices (GO-1b to GO-4).

use corvid_ast::Span;
use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrExternAbi, IrFile, IrStmt};
use corvid_types::Type;

/// Whether `ty` is a grounded `Option`: in native code, a heap value
/// holding the plain option, with its sources keyed by its pointer.
pub fn grounded_option(ty: &Type) -> bool {
    matches!(ty, Type::Grounded(inner) if matches!(**inner, Type::Option(_)))
}

/// The wrapper type whose layout a grounded `Option` of the plain option
/// type `plain` has: the `Some` of an `Option` of it.
pub fn grounded_option_holder(plain: &Type) -> Type {
    Type::Option(Box::new(plain.clone()))
}

/// Whether `ty` is not a grounded `Option` itself but holds one, or is one
/// whose payload holds another: no value stores one yet.
fn nests_grounded_option(ty: &Type) -> bool {
    match ty {
        Type::Grounded(inner) if grounded_option(ty) => inner.mentions(&grounded_option),
        other => other.mentions(&grounded_option),
    }
}

/// The first use of a grounded `Option` in `ir` that native code does not
/// compile yet, in words a build error can show; `None` when every use is
/// one it handles.
pub fn unsupported_grounded_option_use(ir: &IrFile) -> Option<crate::grounded_use::GroundedUse> {
    let mentions = |ty: &Type| ty.mentions(&grounded_option);
    for declared in &ir.types {
        let fields = declared.fields.iter().chain(declared.variants.iter().flat_map(|variant| &variant.fields));
        if fields.into_iter().any(|field| mentions(&field.ty)) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded `Option` in a field of `{}`", declared.name), declared.span, &declared.name));
        }
    }
    for tool in &ir.tools {
        if tool.params.iter().any(|param| mentions(&param.ty)) || mentions(&tool.return_ty) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded `Option` taken or returned by tool `{}`", tool.name), tool.span, &tool.name));
        }
    }
    for prompt in &ir.prompts {
        // A prompt may answer one: its answer is held and given the
        // prompt as its source (GO-2). One shown to a prompt, or inside
        // what a prompt answers, is not built.
        if prompt.params.iter().any(|param| mentions(&param.ty)) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded `Option` shown to prompt `{}`", prompt.name), prompt.span, &prompt.name));
        }
        if nests_grounded_option(&prompt.return_ty) {
            return Some(crate::grounded_use::GroundedUse::in_declaration(format!("a grounded `Option` inside the `{}` prompt `{}` answers", prompt.return_ty.display_name(), prompt.name), prompt.span, &prompt.name));
        }
    }
    for agent in &ir.agents {
        if agent.params.iter().any(|param| nests_grounded_option(&param.ty)) || nests_grounded_option(&agent.return_ty) {
            return Some(crate::grounded_use::GroundedUse::in_agent(format!("a grounded `Option` inside another value in the signature of `{}`", agent.name), agent.span, &agent.name));
        }
        if matches!(agent.extern_abi, Some(IrExternAbi::C))
            && (agent.params.iter().any(|param| mentions(&param.ty)) || mentions(&agent.return_ty))
        {
            return Some(crate::grounded_use::GroundedUse::in_agent(format!("a grounded `Option` taken or returned by exported agent `{}`", agent.name), agent.span, &agent.name));
        }
        let mut found = None;
        corvid_ir::for_each_agent_expr(agent, &mut |expr| {
            if found.is_none() {
                found = unsupported_in_expr(expr).map(|why| (why, expr.span));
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

/// A statement binds, returns or discards a grounded `Option` as it would
/// any heap value. The statements that would read it as a plain value are
/// named here; the expressions inside them are judged by
/// [`unsupported_in_expr`].
fn unsupported_in_stmt(stmt: &IrStmt) -> Option<String> {
    match stmt {
        IrStmt::Let { ty, .. } if nests_grounded_option(ty) => Some(format!("a grounded `Option` inside `{}`", ty.display_name())),
        IrStmt::Yield { value, .. } => grounded_option(&value.ty).then(|| "a grounded `Option` yielded to a stream".to_owned()),
        IrStmt::Approve { args, .. } => {
            args.iter().any(|arg| grounded_option(&arg.ty)).then(|| "a grounded `Option` shown to an approver".to_owned())
        }
        IrStmt::Assign { path, value, .. } => (!path.is_empty() && grounded_option(&value.ty))
            .then(|| "a grounded `Option` stored inside another value".to_owned()),
        IrStmt::Destructure { value, .. } => {
            grounded_option(&value.ty).then(|| "a grounded `Option` taken apart by a destructuring".to_owned())
        }
        // The blocks inside are judged by [`unsupported_in_block`].
        _ => None,
    }
}

/// One expression: what it is made by when it is a grounded `Option`, and
/// how it uses each grounded `Option` directly inside it.
fn unsupported_in_expr(expr: &IrExpr) -> Option<String> {
    if nests_grounded_option(&expr.ty) {
        return Some(format!("a grounded `Option` inside `{}`", expr.ty.display_name()));
    }
    let mut used_by_another = false;
    match &expr.kind {
        // Where the sources are dropped: the plain option is read out.
        IrExprKind::UnwrapGrounded { .. } => {}
        // An agent takes and returns the value itself. A prompt's
        // parameters are judged at its declaration.
        IrExprKind::Call { kind: IrCallKind::Agent { .. } | IrCallKind::Prompt { .. }, .. } => {}
        // Its JSON form is the interpreter's, written by the encoder both
        // tiers share: `{"value": null, "sources": [...]}` for a `None`.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::JsonEncode, args, .. } if args.is_empty() => {}
        // An arm may answer one; the `match` hands on whichever arm ran.
        // A `match` on one tests the holder and binds `Some`'s payload
        // grounded by its sources (`result_match::supports_match`).
        IrExprKind::Match { arms, .. } => {
            if arms.iter().any(|arm| arm.guard.as_ref().is_some_and(|guard| grounded_option(&guard.ty))) {
                return Some("a grounded `Option` as a `match` guard".to_owned());
            }
        }
        _ => corvid_ir::for_each_child_expr(expr, &mut |child| used_by_another |= grounded_option(&child.ty)),
    }
    if used_by_another {
        return Some(
            "a grounded `Option` used by something other than a name, an agent call, `to_json()` or dropping its sources (`unwrap_discarding_sources()`)"
                .to_owned(),
        );
    }
    if !grounded_option(&expr.ty) {
        return None;
    }
    let made_as_one = match &expr.kind {
        IrExprKind::Local { .. } | IrExprKind::Match { .. } => true,
        IrExprKind::Call { kind, .. } => matches!(kind, IrCallKind::Agent { .. } | IrCallKind::Prompt { .. }),
        // A field of a grounded record, with the record's sources.
        IrExprKind::FieldAccess { target, .. } => matches!(target.ty, Type::Grounded(_)),
        // An item of a grounded list, with the list's sources, or a read
        // out of a grounded map or by a grounded key, with theirs (GO-3).
        IrExprKind::Index { target, .. } => {
            matches!(&target.ty, Type::Grounded(inner) if matches!(**inner, Type::List(_))) || crate::grounded_map_read(expr).is_some()
        }
        // A method on a grounded value whose answer is an `Option`, such
        // as `first()` on a grounded list.
        IrExprKind::BuiltinMethod { receiver, args, .. } => crate::grounded_method_call(&expr.ty, receiver, args),
        _ => false,
    };
    (!made_as_one).then(|| {
        "a grounded `Option` made by something other than an agent, a prompt, a field of a grounded record, an item of a grounded list or a method on a grounded value"
            .to_owned()
    })
}
