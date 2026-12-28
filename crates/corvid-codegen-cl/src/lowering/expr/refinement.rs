//! Native checks that a value holds its field's refinement:
//! `between(min, max)` on an `Int` or a `Decimal`, `len_between(min, max)` on a `String`
//! or a `List`, and `not_blank` on a `String`, checked where a record is
//! built and where a field is assigned. A value that breaks one stops the program with the
//! interpreter's message, `` `Search.limit`: Write a number between 1 and 50
//! (this value is 500, which `between(1, 50)` refuses) ``: the compiler embeds the text before and after
//! the value, and a runtime handler writes the three and exits. A refined
//! parameter is checked the same way when a call starts. In a library a
//! record's check may hold its failure for the host instead (LF-3c).

use super::*;

/// The runtime handler for an `Int` outside its `between` bounds.
const INT_HANDLER: &str = "corvid_refinement_violated_int";
/// The runtime handler for a `String` outside its `len_between` bounds or
/// blank where its rule is `not_blank`.
const TEXT_HANDLER: &str = "corvid_refinement_violated_text";
/// In a library build, the handlers that hold the failure when the code
/// tests the slot after the construction, and otherwise stop as above
/// (library failures LF-3c).
const INT_HOLD_HANDLER: &str = "corvid_refinement_hold_int";
const TEXT_HOLD_HANDLER: &str = "corvid_refinement_hold_text";
/// The handlers for a `Decimal` outside its `between` bounds, which show it
/// as its exact text, unquoted, as the interpreter shows a number.
const DECIMAL_HANDLER: &str = "corvid_refinement_violated_decimal";
const DECIMAL_HOLD_HANDLER: &str = "corvid_refinement_hold_decimal";
/// The runtime's exact compare of a `Decimal` with its bounds, by the rule
/// the interpreter asks (`Refinement::admits_decimal`).
const DECIMAL_OUTSIDE: &str = "corvid_decimal_outside";
const DECIMAL_BREAKS_PLACES: &str = "corvid_decimal_breaks_places";
/// Names the field whose rule a value breaks, before the stop, for a
/// server's log (`corvid_runtime::ffi_bridge::rule_to_ask`).
const BREACHED_AT: &str = "corvid_rule_breached_at";

/// Check `value`, about to become `owner.field`, against the field's
/// refinement. A field without one, or of a type the refinement does not
/// constrain, is not checked, as on the interpreter. `holds` when the
/// construction is hoisted in a library and the slot test follows it, so
/// its failure may be held and unwound past (LF-3c).
pub(in crate::lowering) fn hold_refinement(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    owner: &str,
    field: &corvid_ir::IrField,
    value: ClValue,
    holds: bool,
    span: Span,
) -> Result<(), CodegenError> {
    let Some(refinement) = &field.refinement else { return Ok(()) };
    // A server's log names the `check` that would have answered the caller
    // when the stop is on a field `check` can ask (`rule_to_ask`).
    let slot = format!("{owner}.{}", field.name);
    let asked = corvid_ir::rule_can_be_asked(runtime.ir_types.values(), owner, &field.name).then_some(slot.as_str());
    if let Some(rule) = refinement.calc() {
        return emit_rule_check(builder, module, runtime, owner, field, rule, value, holds, asked, span);
    }
    // The interpreter's sentence, from its one copy: the author's words
    // when the rule has them, else the plain sentence a server says.
    let (prefix, suffix) = corvid_ast::rule_refusal(&slot, refinement, field.ty.rule_measures());
    emit_refinement_check(builder, module, runtime, refinement, &field.ty, value, &prefix, &suffix, holds, asked, span)
}

/// Check `value`, the argument for parameter `param` of `callable`,
/// against the parameter's refinement when the call starts (parameter
/// refinements PR-2), with the interpreter's message:
/// `` `limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`) ``.
/// `holds` when the agent's body tests the slot first, in a library.
pub(in crate::lowering) fn hold_parameter_refinement(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    callable: &str,
    param: &corvid_ir::IrParam,
    value: ClValue,
    holds: bool,
    span: Span,
) -> Result<(), CodegenError> {
    let Some(refinement) = &param.refinement else { return Ok(()) };
    let (prefix, suffix) = corvid_ast::argument_refusal(&param.name, refinement, param.ty.rule_measures(), callable);
    emit_refinement_check(builder, module, runtime, refinement, &param.ty, value, &prefix, &suffix, holds, None, span)
}

/// Stop with `prefix`, the value and `suffix` when `value`, of type `ty`,
/// breaks `refinement`; a type the refinement does not constrain is not
/// checked, as on the interpreter. When `holds`, the handler may hold the
/// failure and return, and the code goes on to the slot test after it.
#[allow(clippy::too_many_arguments)]
fn emit_refinement_check(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    refinement: &corvid_ast::Refinement,
    ty: &Type,
    value: ClValue,
    prefix: &str,
    suffix: &str,
    holds: bool,
    asked: Option<&str>,
    span: Span,
) -> Result<(), CodegenError> {
    use corvid_ast::Refinement;
    // A built-in rule on an `Option<T>` holds the value it holds, and
    // `None`, the empty pointer, always passes (`Type::ruled`). The value
    // is the `T` itself, or for an `Option` of a number the payload of
    // its box, and the check is `T`'s, with the same sentence.
    if let option @ Type::Option(_) = untainted(ty) {
        if refinement.calc().is_none() {
            let inner = option.ruled();
            let present = builder.create_block();
            let after = builder.create_block();
            builder.ins().brif(value, present, &[], after, &[]);
            builder.switch_to_block(present);
            builder.seal_block(present);
            let held = if is_native_wide_option_type(option) {
                builder.ins().load(cl_type_for(inner, span)?, MemFlags::trusted(), value, OPTION_PAYLOAD_OFFSET)
            } else {
                value
            };
            emit_refinement_check(builder, module, runtime, refinement, inner, held, prefix, suffix, holds, asked, span)?;
            builder.ins().jump(after, &[]);
            builder.switch_to_block(after);
            builder.seal_block(after);
            return Ok(());
        }
    }
    let mut prefix = prefix.to_string();
    let mut suffix = suffix.to_string();
    // `blank`, when the rule refuses blank text: 1 when this text is.
    let mut blank = None;
    let (measured, shown, min, max, handler) = match (refinement, untainted(ty)) {
        (Refinement::Between { min, max, .. }, Type::Int) => (value, value, *min, *max, if holds { INT_HOLD_HANDLER } else { INT_HANDLER }),
        (Refinement::LenBetween { .. } | Refinement::NotBlank { .. }, Type::String) => {
            let count = module.declare_func_in_func(runtime.string_char_len, builder.func);
            let call = builder.ins().call(count, &[value]);
            let length = builder.inst_results(call)[0];
            // The length bounds the rule gives; `not_blank` alone asks for
            // a character at least, as `Refinement::admits_length` does.
            let (min, max) = refinement.length_bounds().map_or((1, i64::MAX), |(min, max)| (min as i64, max as i64));
            if refinement.refuses_blank() {
                let is_blank = module.declare_func_in_func(runtime.text_is_blank, builder.func);
                let call = builder.ins().call(is_blank, &[value]);
                blank = Some(builder.inst_results(call)[0]);
            }
            (length, value, min, max, if holds { TEXT_HOLD_HANDLER } else { TEXT_HANDLER })
        }
        // A list's length is the first word of its header, as `.len()`
        // reads it; it is shown as its count, as the interpreter shows it.
        (Refinement::LenBetween { min, max, .. }, Type::List(_)) => {
            let length = builder.ins().load(I64, MemFlags::trusted(), value, 0);
            prefix.push_str("a list of ");
            suffix.insert_str(0, " items");
            (length, length, *min as i64, *max as i64, if holds { INT_HOLD_HANDLER } else { INT_HANDLER })
        }
        // A `Decimal` is held as its exact text; the runtime compares it with
        // the bounds as written and answers 1 when it is outside them.
        (Refinement::DecimalBetween { min, max, .. }, Type::Decimal) => {
            let min = lower_string_literal(builder, module, runtime, &min.to_string(), span)?;
            let max = lower_string_literal(builder, module, runtime, &max.to_string(), span)?;
            let mut signature = module.make_signature();
            signature.params.extend([AbiParam::new(I64), AbiParam::new(I64), AbiParam::new(I64)]);
            signature.returns.push(AbiParam::new(I64));
            let outside = module
                .declare_function(DECIMAL_OUTSIDE, Linkage::Import, &signature)
                .map_err(|e| CodegenError::cranelift(format!("declare {DECIMAL_OUTSIDE}: {e}"), span))?;
            let outside = module.declare_func_in_func(outside, builder.func);
            let call = builder.ins().call(outside, &[value, min, max]);
            let flag = builder.inst_results(call)[0];
            (flag, value, 0, 0, if holds { DECIMAL_HOLD_HANDLER } else { DECIMAL_HANDLER })
        }
        // At most `places` decimal places, joined to a range or not: the
        // runtime counts the places as written and compares the bounds
        // exactly, by the interpreter's one rule, and answers 1 when the
        // value breaks either. Unjoined, the bounds are not read.
        (Refinement::AtMostPlaces { places, range, .. }, Type::Decimal) => {
            let (ranged, min, max) = match range {
                Some(range) => (1, range.min.to_string(), range.max.to_string()),
                None => (0, "0".to_string(), "0".to_string()),
            };
            let min = lower_string_literal(builder, module, runtime, &min, span)?;
            let max = lower_string_literal(builder, module, runtime, &max, span)?;
            let places = builder.ins().iconst(I64, i64::from(*places));
            let ranged = builder.ins().iconst(I64, ranged);
            let mut signature = module.make_signature();
            signature.params.extend([AbiParam::new(I64); 5]);
            signature.returns.push(AbiParam::new(I64));
            let breaks = module
                .declare_function(DECIMAL_BREAKS_PLACES, Linkage::Import, &signature)
                .map_err(|e| CodegenError::cranelift(format!("declare {DECIMAL_BREAKS_PLACES}: {e}"), span))?;
            let breaks = module.declare_func_in_func(breaks, builder.func);
            let call = builder.ins().call(breaks, &[value, places, ranged, min, max]);
            let flag = builder.inst_results(call)[0];
            (flag, value, 0, 0, if holds { DECIMAL_HOLD_HANDLER } else { DECIMAL_HANDLER })
        }
        // A calc rule is run, not measured (`emit_rule_check`); the checker
        // refuses one on a parameter.
        (Refinement::Calc(rule), _) => {
            return Err(CodegenError::cranelift(format!("internal compiler error: the calc rule `{}` reached a range check", rule.name), span));
        }
        // A rule on a type native code does not measure is refused, never
        // passed over: a value it cannot check would be kept unchecked
        // where the interpreter stops. The checker admits none today, so
        // this is reached only by a rule added without its native check.
        (rule, ty) => {
            return Err(CodegenError::not_supported(
                format!("checking the rule `{}` on a `{}`; run it with `corvid run`", rule.describe(), ty.display_name()),
                span,
            ));
        }
    };
    let (prefix, suffix) = (prefix.as_str(), suffix.as_str());
    let below = builder.ins().icmp_imm(IntCC::SignedLessThan, measured, min);
    let above = builder.ins().icmp_imm(IntCC::SignedGreaterThan, measured, max);
    let mut breached = builder.ins().bor(below, above);
    if let Some(blank) = blank {
        let is_blank = builder.ins().icmp_imm(IntCC::NotEqual, blank, 0);
        breached = builder.ins().bor(breached, is_blank);
    }
    let stop = builder.create_block();
    let held = builder.create_block();
    builder.ins().brif(breached, stop, &[], held, &[]);

    builder.switch_to_block(stop);
    builder.seal_block(stop);
    let prefix = lower_string_literal(builder, module, runtime, prefix, span)?;
    let suffix = lower_string_literal(builder, module, runtime, suffix, span)?;
    let mut signature = module.make_signature();
    signature.params.extend([AbiParam::new(I64), AbiParam::new(I64), AbiParam::new(I64)]);
    let handler = module
        .declare_function(handler, Linkage::Import, &signature)
        .map_err(|e| CodegenError::cranelift(format!("declare {handler}: {e}"), span))?;
    let handler = module.declare_func_in_func(handler, builder.func);
    if holds {
        // The runtime may hold only during this call: the arguments were
        // lowered before, with nothing testing the slot after them.
        super::set_runtime_may_hold(builder, module, runtime, true);
        builder.ins().call(handler, &[prefix, shown, suffix]);
        super::set_runtime_may_hold(builder, module, runtime, false);
        builder.ins().jump(held, &[]);
    } else {
        emit_breached_at(builder, module, runtime, asked, span)?;
        builder.ins().call(handler, &[prefix, shown, suffix]);
        builder.ins().trap(clir::TrapCode::unwrap_user(3));
    }

    builder.switch_to_block(held);
    builder.seal_block(held);
    Ok(())
}

/// Run the calc `rule` on `value`, about to become `owner.field`, under the
/// rule's budget (`corvid_runtime::ffi_bridge::rule_budget`), and stop with
/// the interpreter's sentence when it answers `false`: the text around the
/// value is [`corvid_ast::CalcRule::refusal`]'s, and the runtime shows the
/// value as its public JSON between it. `holds` as for a range.
#[allow(clippy::too_many_arguments)]
fn emit_rule_check(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    owner: &str,
    field: &corvid_ir::IrField,
    rule: &corvid_ast::CalcRule,
    value: ClValue,
    holds: bool,
    asked: Option<&str>,
    span: Span,
) -> Result<(), CodegenError> {
    let missing = || CodegenError::cranelift(format!("internal compiler error: the calc rule `{}` is not compiled", rule.name), span);
    let calc = DefId(rule.def_id.ok_or_else(missing)?);
    let function = *runtime.rules.functions.get(&calc).ok_or_else(missing)?;
    let slot = format!("{owner}.{}", field.name);

    let slot_text = lower_string_literal(builder, module, runtime, &slot, span)?;
    let rule_text = lower_string_literal(builder, module, runtime, &rule.name, span)?;
    let begin = module.declare_func_in_func(runtime.rules.begin, builder.func);
    builder.ins().call(begin, &[slot_text, rule_text]);
    // The calc takes its parameter as any call does: a parameter it owns
    // is given a reference of its own, and one it borrows is lent.
    let borrowed = runtime
        .agent_borrow_sigs
        .get(&calc)
        .and_then(|borrows| borrows.first())
        .is_some_and(|borrow| matches!(borrow, corvid_ir::ParamBorrow::Borrowed));
    if is_refcounted_type(&field.ty) && !borrowed {
        emit_retain(builder, module, runtime, value);
    }
    let function = module.declare_func_in_func(function, builder.func);
    let call = builder.ins().call(function, &[value]);
    let admitted = builder.inst_results(call)[0];
    let end = module.declare_func_in_func(runtime.rules.end, builder.func);
    builder.ins().call(end, &[]);

    let refused = builder.create_block();
    let held = builder.create_block();
    builder.ins().brif(admitted, held, &[], refused, &[]);

    builder.switch_to_block(refused);
    builder.seal_block(refused);
    let (plan, plan_len, table) = super::super::public_json::json_plan(module, runtime, &field.ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let (before, after) = rule.refusal(&slot);
    let before = lower_string_literal(builder, module, runtime, &before, span)?;
    let after = lower_string_literal(builder, module, runtime, &after, span)?;
    let stop = module.declare_func_in_func(runtime.rules.refused, builder.func);
    if holds {
        super::set_runtime_may_hold(builder, module, runtime, true);
        builder.ins().call(stop, &[value, plan, plan_len, table, before, after]);
        super::set_runtime_may_hold(builder, module, runtime, false);
        builder.ins().jump(held, &[]);
    } else {
        emit_breached_at(builder, module, runtime, asked, span)?;
        builder.ins().call(stop, &[value, plan, plan_len, table, before, after]);
        builder.ins().trap(clir::TrapCode::unwrap_user(3));
    }

    builder.switch_to_block(held);
    builder.seal_block(held);
    Ok(())
}

/// Name the field `asked`, `Type.field`, before a stop on its rule, so a
/// server's log can name the `check` that would have answered the caller
/// (`corvid_rule_breached_at`). Nothing for a field `check` cannot ask.
fn emit_breached_at(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    asked: Option<&str>,
    span: Span,
) -> Result<(), CodegenError> {
    let Some(slot) = asked else { return Ok(()) };
    let slot = lower_string_literal(builder, module, runtime, slot, span)?;
    let mut signature = module.make_signature();
    signature.params.push(AbiParam::new(I64));
    let named = module
        .declare_function(BREACHED_AT, Linkage::Import, &signature)
        .map_err(|e| CodegenError::cranelift(format!("declare {BREACHED_AT}: {e}"), span))?;
    let named = module.declare_func_in_func(named, builder.func);
    builder.ins().call(named, &[slot]);
    Ok(())
}

/// `Tainted<T>` holds a `T` at run time.
fn untainted(ty: &Type) -> &Type {
    match ty {
        Type::Tainted(inner) | Type::Uncertain(inner) => untainted(inner),
        other => other,
    }
}
