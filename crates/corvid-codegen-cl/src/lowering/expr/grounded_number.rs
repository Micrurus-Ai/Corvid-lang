//! Lowering a grounded number (grounded methods GM-4a).
//!
//! A `Grounded<Int>`, `Grounded<Float>` or `Grounded<Bool>` is a
//! reference-counted heap value whose 8-byte payload holds the number's
//! bits; the runtime keeps its sources keyed by its pointer and forgets
//! them when it is freed. This file reads the number out of one, makes one
//! from a number and the sources gathered for it, and lowers an operator
//! whose result is one. `crate::grounded_number` lists the uses that reach
//! here; every other use is refused before lowering.

use super::*;

/// The plain type a grounded type wraps; any other type is itself.
pub(in crate::lowering) fn ungrounded(ty: &Type) -> &Type {
    match ty {
        Type::Grounded(inner) => inner,
        other => other,
    }
}

/// The number a grounded number holds, as a value of its plain type
/// `plain`. Reads the payload and takes no reference.
pub(in crate::lowering) fn read_grounded_number(builder: &mut FunctionBuilder, grounded: ClValue, plain: &Type) -> ClValue {
    let bits = builder.ins().load(I64, MemFlags::trusted(), grounded, 0);
    match plain {
        Type::Bool => builder.ins().ireduce(I8, bits),
        Type::Float => builder.ins().bitcast(F64, MemFlags::new(), bits),
        _ => bits,
    }
}

/// [`read_grounded_number`] for a grounded number the caller owns, which
/// is released once read.
pub(in crate::lowering) fn take_grounded_number(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    grounded: ClValue,
    plain: &Type,
) -> ClValue {
    let number = read_grounded_number(builder, grounded, plain);
    emit_release(builder, module, runtime, grounded);
    number
}

/// A plain number's bits, as the payload of a grounded number holds them.
fn number_bits(builder: &mut FunctionBuilder, number: ClValue, plain: &Type) -> ClValue {
    match plain {
        Type::Bool => builder.ins().uextend(I64, number),
        Type::Float => builder.ins().bitcast(I64, MemFlags::new(), number),
        _ => number,
    }
}

/// End a gathering of sources (`corvid_grounded_sources_begin`) by
/// attaching them to `value`, a value of the plain type `plain`, and
/// answer the grounded value: `value` itself for a string or another heap
/// value, a new grounded number, with one reference, for a number or
/// boolean, and a new holder, with one reference, for an `Option`, whose
/// `None` has no address to key sources by (GO-1).
pub(in crate::lowering) fn attach_gathered_sources(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    value: ClValue,
    plain: &Type,
) -> Result<ClValue, CodegenError> {
    let value = if matches!(plain, Type::Option(_)) {
        super::hold_grounded_option(builder, module, runtime, value, plain)?
    } else {
        value
    };
    // The kinds are the runtime's own codes, never a copy of them.
    use corvid_runtime::catalog_c_api::{GROUNDED_FIELD_NUMBER, GROUNDED_FIELD_POINTER, GROUNDED_FIELD_STRING};
    let (word, kind) = if matches!(plain, Type::Int | Type::Bool | Type::Float) {
        (number_bits(builder, value, plain), GROUNDED_FIELD_NUMBER)
    } else if *plain == Type::String {
        (value, GROUNDED_FIELD_STRING)
    } else if is_refcounted_type(plain) || matches!(plain, Type::Option(_)) {
        (value, GROUNDED_FIELD_POINTER)
    } else {
        // A value with no pointer to key sources by: the gathering is
        // ended and nothing is attached.
        (builder.ins().iconst(I64, 0), GROUNDED_FIELD_POINTER)
    };
    let kind_value = builder.ins().iconst(I64, kind);
    let attach = module.declare_func_in_func(runtime.grounded_sources_attach, builder.func);
    let call = builder.ins().call(attach, &[word, kind_value]);
    Ok(if kind == GROUNDED_FIELD_NUMBER { builder.inst_results(call)[0] } else { value })
}

/// Give `value`, of the plain type `plain`, the sources of the grounded
/// heap value `from` (a record its field was read from, a list its item
/// was), and answer the grounded value: `value` itself, or a new grounded
/// number with one reference for a number or boolean, or a new holder with
/// one reference for an `Option`.
pub(in crate::lowering) fn give_sources(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    from: ClValue,
    value: ClValue,
    plain: &Type,
) -> Result<ClValue, CodegenError> {
    let begin = module.declare_func_in_func(runtime.grounded_sources_begin, builder.func);
    builder.ins().call(begin, &[]);
    let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
    builder.ins().call(add, &[from]);
    attach_gathered_sources(builder, module, runtime, value, plain)
}

/// A grounded number read from a field of the grounded record at
/// `record`: a new grounded number, with one reference, holding the
/// field's number, with the field's own sources first and the record's
/// after, at the lower of the two confidences, as the interpreter reads
/// it (`read_field`). `field`, owned by the caller, is released.
pub(in crate::lowering) fn merge_field_sources(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    record: ClValue,
    field: ClValue,
    plain: &Type,
) -> Result<ClValue, CodegenError> {
    let begin = module.declare_func_in_func(runtime.grounded_sources_begin, builder.func);
    builder.ins().call(begin, &[]);
    let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
    builder.ins().call(add, &[field]);
    builder.ins().call(add, &[record]);
    let number = take_grounded_number(builder, module, runtime, field, plain);
    attach_gathered_sources(builder, module, runtime, number, plain)
}

/// An operator whose result is a grounded number, by the contagion law:
/// `first + second`, `count > 3`, `not found`, `row.text == label`. Each
/// grounded operand is a name the expansion bound, so its sources are
/// gathered here from the name while it is alive. The operator then runs
/// on the plain values, through the lowering it already has (checked
/// arithmetic included), with each grounded number read where its sources
/// are dropped, and the result is a new grounded number carrying every
/// operand's sources in operand order, recorded as the interpreter records
/// them.
#[allow(clippy::too_many_arguments)]
pub(in crate::lowering) fn lower_grounded_operator(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let mut plain = expr.clone();
    plain.ty = ungrounded(&expr.ty).clone();
    let operands: Vec<&mut IrExpr> = match &mut plain.kind {
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => vec![left.as_mut(), right.as_mut()],
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => vec![operand.as_mut()],
        _ => return Err(CodegenError::cranelift("a grounded operator must be an operator — compiler bug", expr.span)),
    };
    // A binary operator's result records the operator and each operand's
    // chain in order, a plain operand's being empty, as the interpreter
    // records it. A unary operator's result keeps its operand's sources.
    let derived = match &expr.kind {
        IrExprKind::BinOp { op, .. } | IrExprKind::WrappingBinOp { op, .. } => Some(op.provenance_label()),
        _ => None,
    };
    let begin = module.declare_func_in_func(runtime.grounded_sources_begin, builder.func);
    builder.ins().call(begin, &[]);
    for operand in operands {
        if !matches!(operand.ty, Type::Grounded(_)) {
            if derived.is_some() {
                let plain_operand = builder.ins().iconst(I64, 0);
                let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
                builder.ins().call(add, &[plain_operand]);
            }
            continue;
        }
        let IrExprKind::Local { local_id, name } = &operand.kind else {
            return Err(CodegenError::not_supported(
                "an operator on a grounded value that is not bound to a name is not yet supported by native code here; bind the value to a name first",
                operand.span,
            ));
        };
        let (var, _) = env.get(local_id).ok_or_else(|| {
            CodegenError::cranelift(format!("no variable for local `{name}` — compiler bug"), operand.span)
        })?;
        // A borrowed read: no reference is taken, and the operator below
        // is what consumes the name.
        let pointer = builder.use_var(*var);
        let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
        builder.ins().call(add, &[pointer]);
        let inner = ungrounded(&operand.ty).clone();
        if crate::grounded_scalar(&operand.ty) {
            // Read where the sources are dropped, as the program's own
            // coercions are.
            let grounded = std::mem::replace(operand, IrExpr { kind: IrExprKind::OptionNone, ty: Type::Nothing, span: expr.span });
            *operand = IrExpr { span: grounded.span, kind: IrExprKind::UnwrapGrounded { value: Box::new(grounded) }, ty: inner };
        } else {
            // A grounded string, record or list is the value itself; a
            // comparison of one borrows it, as the ownership analysis
            // counts it (`compares_structurally`).
            operand.ty = inner;
        }
    }
    if let Some(label) = derived {
        let label = super::super::prompt::emit_string_const(builder, module, runtime, label, expr.span)?;
        let derive = module.declare_func_in_func(runtime.grounded_sources_derive, builder.func);
        builder.ins().call(derive, &[label]);
        emit_release(builder, module, runtime, label);
    }
    let value = lower_expr(builder, &plain, current_return_ty, env, func_ids_by_def, module, runtime)?;
    attach_gathered_sources(builder, module, runtime, value, &plain.ty)
}
