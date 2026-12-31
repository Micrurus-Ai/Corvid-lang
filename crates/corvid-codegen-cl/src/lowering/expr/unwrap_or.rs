//! `unwrap_or` on an `Option` and on a `Result`: the payload when there is
//! one, the fallback when there is not. `ok_or` on an `Option` is the same
//! choice with the answer wrapped: the payload in an `Ok`, the fallback in
//! an `Err`.
//!
//! The fallback is evaluated first, whatever the receiver holds, as the
//! interpreter evaluates a method's arguments before the method runs. The
//! receiver and the fallback are a method's operands, which the ownership
//! analysis reads as borrowed: a bare name is read without a reference of
//! its own, anything else is a value made here. So whichever of the two
//! becomes the answer gets a reference if it was a name, and whichever
//! does not is released if it was made here.

use super::*;

/// One operand: its value, and whether it is a name's value, read without
/// a reference of its own.
struct Operand {
    value: ClValue,
    borrowed: bool,
    counted: bool,
}

impl Operand {
    /// The operand becomes the answer, which is always the caller's own.
    fn keep(&self, builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
        if self.counted && self.borrowed {
            emit_retain(builder, module, runtime, self.value);
        }
    }

    /// The operand is not the answer.
    fn discard(&self, builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
        if self.counted && !self.borrowed {
            emit_release(builder, module, runtime, self.value);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_unwrap_or(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    receiver: &IrExpr,
    fallback: &IrExpr,
    ok_or: bool,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let (value, borrowed) =
        lower_container_maybe_borrowed(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
    let held = Operand { value, borrowed, counted: true };
    let (value, borrowed) =
        lower_container_maybe_borrowed(builder, fallback, current_return_ty, env, func_ids_by_def, module, runtime)?;
    // `ok_or` answers a `Result` that wraps the payload or the fallback;
    // `unwrap_or` answers the payload's type, which may itself be a
    // `Result` (`Option<Result<T, E>>.unwrap_or(Ok(x))`), so which one
    // this is is the method's, never read from the types.
    let wrapped = ok_or;
    let (payload_ty, fallback_ty) = match (&expr.ty, &receiver.ty) {
        (Type::Result(_, err), Type::Option(inner)) if ok_or => (&**inner, &**err),
        _ => (&expr.ty, &expr.ty),
    };
    let other = Operand { value, borrowed, counted: is_refcounted_type(fallback_ty) };
    let layout = cl_type_for(payload_ty, expr.span)?;
    let answer_layout = if wrapped { I64 } else { layout };

    let present = builder.create_block();
    let absent = builder.create_block();
    let merge = builder.create_block();
    let answer = builder.append_block_param(merge, answer_layout);

    // Where the payload is read from, when it is not the receiver itself.
    let payload_at = match &receiver.ty {
        // An `Option` of a counted value is the value, or nothing.
        Type::Option(_) if !option_uses_wrapper(&receiver.ty) => {
            builder.ins().brif(held.value, present, &[], absent, &[]);
            None
        }
        // Any other `Option` is a box, or nothing.
        Type::Option(_) => {
            builder.ins().brif(held.value, present, &[], absent, &[]);
            Some(OPTION_PAYLOAD_OFFSET)
        }
        Type::Result(_, _) => {
            let tag = builder.ins().load(I64, MemFlags::trusted(), held.value, RESULT_TAG_OFFSET);
            let is_ok = builder.ins().icmp_imm(IntCC::Equal, tag, RESULT_TAG_OK);
            builder.ins().brif(is_ok, present, &[], absent, &[]);
            Some(RESULT_PAYLOAD_OFFSET)
        }
        _ => return Err(CodegenError::cranelift("`unwrap_or` on a value that is neither an `Option` nor a `Result`", expr.span)),
    };

    builder.switch_to_block(present);
    builder.seal_block(present);
    let payload = match payload_at {
        None => {
            held.keep(builder, module, runtime);
            held.value
        }
        Some(offset) => {
            let payload = builder.ins().load(layout, MemFlags::trusted(), held.value, offset);
            if is_refcounted_type(payload_ty) {
                emit_retain(builder, module, runtime, payload);
            }
            held.discard(builder, module, runtime);
            payload
        }
    };
    other.discard(builder, module, runtime);
    let payload = if wrapped {
        emit_result_wrapper_value(builder, module, runtime, &expr.ty, payload, payload_ty, RESULT_TAG_OK, expr.span)?
    } else {
        payload
    };
    builder.ins().jump(merge, &[payload.into()]);

    builder.switch_to_block(absent);
    builder.seal_block(absent);
    // An absent `Option` is nothing, with nothing to release; an `Err` is
    // a box that holds its error.
    if matches!(receiver.ty, Type::Result(_, _)) {
        held.discard(builder, module, runtime);
    }
    other.keep(builder, module, runtime);
    let fallback = if wrapped {
        emit_result_wrapper_value(builder, module, runtime, &expr.ty, other.value, fallback_ty, RESULT_TAG_ERR, expr.span)?
    } else {
        other.value
    };
    builder.ins().jump(merge, &[fallback.into()]);

    builder.switch_to_block(merge);
    builder.seal_block(merge);
    Ok(answer)
}
