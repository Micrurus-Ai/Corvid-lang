//! `Type.field.check(value)` in native code: asking a field's rule of a
//! value before it is stored (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! The answer is `Ok(value)` when the field's rule admits the value, and
//! `Err(Refused)` when it does not. The runtime's `corvid_rule_check` asks
//! the rule, by the one reading of a rule both engines share, and writes
//! the four texts of the `Refused` record; compiled code builds the record
//! and the `Result` around it.
//!
//! The value is a method's operand, which the ownership analysis reads as
//! borrowed when it is a bare name: the `Ok` answer takes a reference of
//! its own then, and a value made here is released when the answer is an
//! `Err`.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_rule_check(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    receiver: &IrExpr,
    args: &[IrExpr],
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let span = expr.span;
    let Some((owner, field)) = corvid_ir::rule_check_field(corvid_types::BuiltinMethodKind::RuleCheck, args) else {
        return Err(CodegenError::cranelift("internal compiler error: a rule check that names no field", span));
    };
    let Type::Result(value_ty, _) = &expr.ty else {
        return Err(CodegenError::cranelift(
            format!("internal compiler error: a rule check typed `{}`, not a Result", runtime.type_name(&expr.ty)),
            span,
        ));
    };
    let refused_typeinfo = runtime.struct_typeinfos.get(&corvid_types::REFUSED_TYPE_ID).copied().ok_or_else(|| {
        CodegenError::cranelift("internal compiler error: no typeinfo was emitted for `Refused`, which a rule check answers", span)
    })?;
    let (plan, plan_len, table) = crate::lowering::public_json::json_plan(module, runtime, &Type::Struct(owner), span)?;

    let (value, borrowed) =
        lower_container_maybe_borrowed(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
    // A whole number written for a `Float` field is the number it names,
    // as where a record is built.
    let value = if **value_ty == Type::Float && receiver.ty == Type::Int {
        builder.ins().fcvt_from_sint(F64, value)
    } else {
        value
    };
    let counted = is_refcounted_type(value_ty);
    let word = match builder.func.dfg.value_type(value) {
        I8 => builder.ins().uextend(I64, value),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        _ => value,
    };

    let texts = corvid_types::refused_fields().len();
    let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(
        clir::StackSlotKind::ExplicitSlot,
        (texts as u32) * 8,
        3,
    ));
    let refused_at = builder.ins().stack_addr(I64, slot, 0);
    let name = lower_string_literal(builder, module, runtime, field, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let check = module.declare_func_in_func(runtime.rule_check, builder.func);
    let call = builder.ins().call(check, &[word, plan, plan_len, table, name, refused_at]);
    let refused = builder.inst_results(call)[0];

    let admitted = builder.create_block();
    let breached = builder.create_block();
    let merge = builder.create_block();
    let answer = builder.append_block_param(merge, I64);
    builder.ins().brif(refused, breached, &[], admitted, &[]);

    builder.switch_to_block(admitted);
    builder.seal_block(admitted);
    if counted && borrowed {
        emit_retain(builder, module, runtime, value);
    }
    let ok = emit_result_wrapper_value(builder, module, runtime, &expr.ty, value, value_ty, RESULT_TAG_OK, span)?;
    builder.ins().jump(merge, &[ok.into()]);

    builder.switch_to_block(breached);
    builder.seal_block(breached);
    if counted && !borrowed {
        emit_release(builder, module, runtime, value);
    }
    let size = builder.ins().iconst(I64, struct_payload_bytes(texts));
    let info = module.declare_data_in_func(refused_typeinfo, builder.func);
    let info = builder.ins().symbol_value(I64, info);
    let alloc = module.declare_func_in_func(runtime.alloc_typed, builder.func);
    let call = builder.ins().call(alloc, &[size, info]);
    let record = builder.inst_results(call)[0];
    for index in 0..texts {
        let offset = (index as i32) * 8;
        let text = builder.ins().stack_load(I64, slot, offset);
        builder.ins().store(MemFlags::trusted(), text, record, (index as i32) * STRUCT_FIELD_SLOT_BYTES);
    }
    let error_ty = Type::Struct(corvid_types::REFUSED_TYPE_ID);
    let err = emit_result_wrapper_value(builder, module, runtime, &expr.ty, record, &error_ty, RESULT_TAG_ERR, span)?;
    builder.ins().jump(merge, &[err.into()]);

    builder.switch_to_block(merge);
    builder.seal_block(merge);
    Ok(answer)
}
