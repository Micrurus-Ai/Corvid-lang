use super::*;

/// Each failed constructor branches to the next arm before reading its payload.
///
/// A name a pattern binds is a view into the subject, which the `match`
/// keeps alive, so nothing is retained for it. The one exception is a
/// value the pattern has to make: the payload of a grounded `Option`,
/// which as a number or an `Option` becomes a new grounded value. Each is
/// pushed to `made`, and the `match` releases them when the arm is done.
#[allow(clippy::too_many_arguments)]
fn match_pattern(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    pattern: &corvid_ir::IrPattern,
    ty: &Type,
    value: ClValue,
    miss: clir::Block,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    made: &mut Vec<ClValue>,
    span: Span,
) -> Result<bool, CodegenError> {
    use corvid_ir::IrPattern;
    let (condition, payload) = match (pattern, ty) {
        // A grounded `Option` is a heap value holding the plain option
        // (native grounded option GO-1): `None` is an empty holder.
        (IrPattern::None_, Type::Grounded(_)) if crate::grounded_option(ty) => {
            let option = builder.ins().load(I64, MemFlags::trusted(), value, OPTION_PAYLOAD_OFFSET);
            (builder.ins().icmp_imm(IntCC::Equal, option, 0), None)
        }
        // `Some(x)` on one binds the payload grounded by the holder's
        // sources, as a field read out of a grounded record is grounded by
        // the record's. A payload that is grounded already keeps its own.
        (IrPattern::Some_(bound), Type::Grounded(inner)) if crate::grounded_option(ty) => {
            let Type::Option(item) = inner.as_ref() else { unreachable!("a grounded `Option` holds an `Option`") };
            let option = builder.ins().load(I64, MemFlags::trusted(), value, OPTION_PAYLOAD_OFFSET);
            let condition = builder.ins().icmp_imm(IntCC::NotEqual, option, 0);
            let matched = builder.create_block();
            builder.ins().brif(condition, matched, &[], miss, &[]);
            builder.switch_to_block(matched);
            builder.seal_block(matched);
            match bound.as_ref() {
                IrPattern::Wildcard => {}
                IrPattern::Bind { local_id, .. } => {
                    let payload = if option_uses_wrapper(inner) {
                        builder.ins().load(cl_type_for(item, span)?, MemFlags::trusted(), option, OPTION_PAYLOAD_OFFSET)
                    } else {
                        option
                    };
                    let (bound_ty, grounded) = if matches!(**item, Type::Grounded(_)) {
                        ((**item).clone(), payload)
                    } else {
                        let makes_one = matches!(**item, Type::Int | Type::Bool | Type::Float | Type::Option(_));
                        // A new holder takes a reference to what it holds.
                        if matches!(**item, Type::Option(_)) && is_refcounted_type(item) {
                            emit_retain(builder, module, runtime, payload);
                        }
                        let grounded = give_sources(builder, module, runtime, value, payload, item)?;
                        if makes_one {
                            builder.declare_value_needs_stack_map(grounded);
                            made.push(grounded);
                        }
                        (Type::Grounded(item.clone()), grounded)
                    };
                    let layout = cl_type_for(&bound_ty, span)?;
                    let var = runtime.declare_variable(builder, layout);
                    builder.def_var(var, grounded);
                    env.insert(*local_id, (var, layout));
                }
                // A pattern that binds no name only tests the payload, so
                // it is matched against the plain one: nothing it makes
                // needs the holder's sources.
                inner_pattern if bound_by(inner_pattern).is_empty() => {
                    let payload = if option_uses_wrapper(inner) {
                        builder.ins().load(cl_type_for(item, span)?, MemFlags::trusted(), option, OPTION_PAYLOAD_OFFSET)
                    } else {
                        option
                    };
                    match_pattern(builder, module, runtime, inner_pattern, item, payload, miss, env, made, span)?;
                }
                _ => {
                    return Err(CodegenError::not_supported(
                        "a pattern inside `Some(...)` on a grounded `Option` that names a value inside another pattern requires the interpreter",
                        span,
                    ))
                }
            }
            return Ok(true);
        }
        (IrPattern::Wildcard, _) => return Ok(false),
        (IrPattern::Bind { local_id, .. }, _) => {
            let layout = cl_type_for(ty, span)?;
            let var = runtime.declare_variable(builder, layout);
            builder.def_var(var, value);
            env.insert(*local_id, (var, layout));
            return Ok(false);
        }
        (IrPattern::Variant { owner, variant_index, args, .. }, _) => {
            let owner = &crate::conflict_record::sum_type_of(*owner, ty);
            let variant = runtime.ir_types.get(owner).and_then(|t| t.variants.get(*variant_index as usize))
                .filter(|v| v.fields.len() == args.len())
                .ok_or_else(|| CodegenError::cranelift("invalid variant pattern layout", span))?;
            let tag = builder.ins().load(I64, MemFlags::trusted(), value, 0);
            let condition = builder.ins().icmp_imm(IntCC::Equal, tag, i64::from(*variant_index));
            let matched = builder.create_block();
            builder.ins().brif(condition, matched, &[], miss, &[]);
            builder.switch_to_block(matched);
            builder.seal_block(matched);
            for (index, (arg, field)) in args.iter().zip(&variant.fields).enumerate() {
                if matches!(arg, IrPattern::Wildcard) { continue; }
                let offset = (index as i32 + 1) * STRUCT_FIELD_SLOT_BYTES;
                let payload = builder.ins().load(cl_type_for(&field.ty, span)?, MemFlags::trusted(), value, offset);
                match_pattern(builder, module, runtime, arg, &field.ty, payload, miss, env, made, span)?;
            }
            return Ok(true);
        }
        // A literal is compared with the value: a whole number and a
        // boolean by their bits, a text by the runtime's comparison,
        // which reads both and takes neither.
        // A literal against a grounded number: the number is read from
        // its heap value, with no reference taken, and compared as a plain
        // one is.
        (IrPattern::Literal(corvid_ir::IrLiteral::Float(wanted)), Type::Grounded(inner)) if **inner == Type::Float => {
            let number = read_grounded_number(builder, value, inner);
            let wanted = builder.ins().f64const(*wanted);
            (builder.ins().fcmp(FloatCC::Equal, number, wanted), None)
        }
        (IrPattern::Literal(literal @ (corvid_ir::IrLiteral::Int(_) | corvid_ir::IrLiteral::Bool(_))), Type::Grounded(inner))
            if crate::grounded_scalar(ty) =>
        {
            let number = read_grounded_number(builder, value, inner);
            let wanted = match literal {
                corvid_ir::IrLiteral::Int(number) => *number,
                corvid_ir::IrLiteral::Bool(flag) => i64::from(*flag),
                _ => unreachable!("matched above"),
            };
            (builder.ins().icmp_imm(IntCC::Equal, number, wanted), None)
        }
        (IrPattern::Literal(corvid_ir::IrLiteral::Int(number)), Type::Int) => {
            (builder.ins().icmp_imm(IntCC::Equal, value, *number), None)
        }
        // By IEEE equality, as `==` compares two of them: `0.0` matches
        // `-0.0`, and nothing matches NaN.
        (IrPattern::Literal(corvid_ir::IrLiteral::Float(wanted)), Type::Float) => {
            let wanted = builder.ins().f64const(*wanted);
            (builder.ins().fcmp(FloatCC::Equal, value, wanted), None)
        }
        (IrPattern::Literal(corvid_ir::IrLiteral::Bool(flag)), Type::Bool) => {
            (builder.ins().icmp_imm(IntCC::Equal, value, i64::from(*flag)), None)
        }
        // A grounded text is the text itself, its sources kept against its
        // address, so it is compared as a plain one is.
        (IrPattern::Literal(corvid_ir::IrLiteral::String(text)), Type::String)
        | (IrPattern::Literal(corvid_ir::IrLiteral::String(text)), Type::Grounded(_))
            if matches!(ty.ungrounded(), Type::String) =>
        {
            let literal = lower_string_literal(builder, module, runtime, text, span)?;
            let equal = module.declare_func_in_func(runtime.string_eq, builder.func);
            let call = builder.ins().call(equal, &[value, literal]);
            let equal = builder.inst_results(call)[0];
            emit_release(builder, module, runtime, literal);
            (builder.ins().icmp_imm(IntCC::NotEqual, equal, 0), None)
        }
        // An exact decimal or a duration is held as its canonical text,
        // and two texts can name one value (`2.5` and `2.50`). So the
        // literal is compared by the type's own order, the comparison
        // `==` makes between two of them, never as text.
        (IrPattern::Literal(corvid_ir::IrLiteral::Decimal(_)), Type::Decimal) | (IrPattern::Literal(corvid_ir::IrLiteral::Duration(_)), Type::Duration) => {
            let (text, compare) = match pattern {
                IrPattern::Literal(corvid_ir::IrLiteral::Decimal(decimal)) => {
                    (decimal.to_string(), runtime.decimal_operations.get(&crate::decimal_methods::DecimalOperation::Compare))
                }
                IrPattern::Literal(corvid_ir::IrLiteral::Duration(duration)) => {
                    (duration.to_string(), runtime.time_operations.get(&crate::time_methods::TimeOperation::DurationCompare))
                }
                _ => unreachable!("matched above"),
            };
            let compare = compare.ok_or_else(|| CodegenError::cranelift("the comparison a literal pattern needs was not declared", span))?;
            let wanted = lower_string_literal(builder, module, runtime, &text, span)?;
            let compare = module.declare_func_in_func(*compare, builder.func);
            let call = builder.ins().call(compare, &[value, wanted]);
            let order = builder.inst_results(call)[0];
            emit_release(builder, module, runtime, wanted);
            (builder.ins().icmp_imm(IntCC::Equal, order, 0), None)
        }
        (IrPattern::None_, Type::Option(_)) => {
            (builder.ins().icmp_imm(IntCC::Equal, value, 0), None)
        }
        (IrPattern::Some_(inner), Type::Option(t)) => {
            let offset = option_uses_wrapper(ty).then_some(OPTION_PAYLOAD_OFFSET);
            (
                builder.ins().icmp_imm(IntCC::NotEqual, value, 0),
                Some((inner, t, offset)),
            )
        }
        (IrPattern::Ok_(inner), Type::Result(t, _))
        | (IrPattern::Err_(inner), Type::Result(_, t)) => {
            let tag = builder
                .ins()
                .load(I64, MemFlags::trusted(), value, RESULT_TAG_OFFSET);
            let test = if matches!(pattern, IrPattern::Ok_(_)) {
                IntCC::Equal
            } else {
                IntCC::NotEqual
            };
            (
                builder.ins().icmp_imm(test, tag, RESULT_TAG_OK),
                Some((inner, t, Some(RESULT_PAYLOAD_OFFSET))),
            )
        }
        _ => {
            return Err(CodegenError::not_supported(
                crate::result_match::pattern_refusal(pattern, &ty.display_name()),
                span,
            ))
        }
    };
    let matched = builder.create_block();
    builder.ins().brif(condition, matched, &[], miss, &[]);
    builder.switch_to_block(matched);
    builder.seal_block(matched);
    if let Some((inner, t, offset)) = payload {
        if !matches!(inner.as_ref(), IrPattern::Wildcard) {
            let value = match offset {
                Some(offset) => {
                    builder
                        .ins()
                        .load(cl_type_for(t, span)?, MemFlags::trusted(), value, offset)
                }
                None => value,
            };
            match_pattern(builder, module, runtime, inner, t, value, miss, env, made, span)?;
        }
    }
    Ok(true)
}

pub(super) fn lower_match(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    scrutinee: &IrExpr,
    arms: &[corvid_ir::IrMatchArm],
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    // `supports_match` is the one list of subjects and patterns; an
    // `Option` or a `Result` must also be one native code lays out.
    if !crate::result_match::supports_match(&scrutinee.ty, arms)
        || (matches!(scrutinee.ty, Type::Option(_)) && !is_native_option_type(&scrutinee.ty))
        || (matches!(scrutinee.ty, Type::Result(_, _)) && !is_native_result_type(&scrutinee.ty))
    {
        return Err(CodegenError::not_supported(
            crate::result_match::match_refusal(&scrutinee.ty, &scrutinee.ty.display_name(), arms),
            expr.span,
        ));
    }
    let (result, borrowed) = lower_container_maybe_borrowed(
        builder,
        scrutinee,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;
    let join = builder.create_block();
    let ty = if expr.ty == Type::Nothing {
        I64
    } else {
        cl_type_for(&expr.ty, expr.span)?
    };
    let output = builder.append_block_param(join, ty);
    // A later arm is tried only when every earlier one failed, and a name
    // the pattern of an arm with a guard bound keeps that value when the
    // guard fails, as on the interpreter: `Ok(v) if v > 9 -> ...`, then
    // `Ok(_) -> v + 1`. Each such name has one variable for the later
    // arms, given the value on each failed guard; `handed_on` maps the
    // name to it. The checker allows a later arm to read the name only
    // where every arm that can hand it on gave it one type.
    let mut handed_on: HashMap<LocalId, (Variable, clir::Type)> = HashMap::new();
    // Names a failed guard let go of (a value the pattern made, see
    // `match_pattern`), which a later arm must not read.
    let mut let_go: Vec<LocalId> = Vec::new();
    // A name bound before the `match` holds that value in a later arm
    // until a failed guard hands it another.
    let mut held_before: Vec<LocalId> = Vec::new();
    for arm in arms.iter().filter(|arm| arm.guard.is_some()) {
        for local in bound_by(&arm.pattern) {
            if let (Some(&(outer, layout)), false) = (env.get(&local), handed_on.contains_key(&local)) {
                let var = runtime.declare_variable(builder, layout);
                let value = builder.use_var(outer);
                builder.def_var(var, value);
                handed_on.insert(local, (var, layout));
                held_before.push(local);
            }
        }
    }
    for (arm_index, arm) in arms.iter().enumerate() {
        refuse_a_read_native_code_does_not_hand_on(arm, &let_go, &held_before)?;
        let next = builder.create_block();
        let mut arm_env = env.clone();
        arm_env.extend(handed_on.iter().map(|(local, slot)| (*local, *slot)));
        // What the pattern made for its names, let go when the arm is done.
        let mut made = Vec::new();
        let can_miss = match_pattern(
            builder,
            module,
            runtime,
            &arm.pattern,
            &scrutinee.ty,
            result,
            next,
            &mut arm_env,
            &mut made,
            arm.span,
        )?;
        let lower_operand =
            |builder: &mut FunctionBuilder, operand: &IrExpr, module: &mut ObjectModule| {
                let enclosing = runtime.in_match_operand.replace(true);
                let value = lower_expr(
                    builder,
                    operand,
                    current_return_ty,
                    &arm_env,
                    func_ids_by_def,
                    module,
                    runtime,
                );
                runtime.in_match_operand.set(enclosing);
                value
            };
        if let Some(guard) = &arm.guard {
            let test = lower_operand(builder, guard, module)?;
            let body = builder.create_block();
            let bound = bound_by(&arm.pattern);
            if made.is_empty() && bound.is_empty() {
                builder.ins().brif(test, body, &[], next, &[]);
            } else {
                let refused = builder.create_block();
                builder.ins().brif(test, body, &[], refused, &[]);
                builder.switch_to_block(refused);
                builder.seal_block(refused);
                if made.is_empty() {
                    // A failed guard hands the later arms what the
                    // pattern bound.
                    for local in bound {
                        let Some(&(own, layout)) = arm_env.get(&local) else { continue };
                        let (var, _) = *handed_on
                            .entry(local)
                            .or_insert_with(|| (runtime.declare_variable(builder, layout), layout));
                        let value = builder.use_var(own);
                        builder.def_var(var, value);
                    }
                } else {
                    // A guard that fails lets go of what the pattern made
                    // before the next arm is tried, so what this pattern
                    // bound is not handed on.
                    for value in &made {
                        emit_release(builder, module, runtime, *value);
                    }
                    let_go.extend(bound);
                }
                builder.ins().jump(next, &[]);
            }
            builder.switch_to_block(body);
            builder.seal_block(body);
        }
        let value = lower_operand(builder, &arm.body, module)?;
        // The body took its own reference to anything it kept.
        for made in &made {
            emit_release(builder, module, runtime, *made);
        }
        builder.ins().jump(join, &[value.into()]);
        if !can_miss && arm.guard.is_none() {
            break;
        }
        builder.switch_to_block(next);
        builder.seal_block(next);
        if arm_index + 1 == arms.len() {
            // Exhaustiveness is checked before lowering.
            builder.ins().trap(clir::TrapCode::unwrap_user(2));
        }
    }
    builder.switch_to_block(join);
    builder.seal_block(join);
    // A number or a boolean subject is not a heap value.
    if !borrowed && is_refcounted_type(&scrutinee.ty) {
        emit_release(builder, module, runtime, result);
    }
    Ok(output)
}

/// Every name `pattern` binds.
fn bound_by(pattern: &corvid_ir::IrPattern) -> Vec<LocalId> {
    let mut bound = Vec::new();
    pattern.bound_locals(&mut bound);
    bound
}

/// Refuse `arm` when its guard or body reads a name native code does not
/// hand on from an earlier arm yet, naming it:
///
/// - one in `let_go`: bound out of a grounded `Option` by an arm whose
///   guard failed, a value native code releases when the guard fails;
/// - one in `held_before`, bound before the `match` and again by a
///   guarded arm's pattern, read as a value counted by reference: the
///   later arm reads either value, and the release of the one from
///   before the `match` is placed as if the arm read only the pattern's.
fn refuse_a_read_native_code_does_not_hand_on(
    arm: &corvid_ir::IrMatchArm,
    let_go: &[LocalId],
    held_before: &[LocalId],
) -> Result<(), CodegenError> {
    if let_go.is_empty() && held_before.is_empty() {
        return Ok(());
    }
    let own = bound_by(&arm.pattern);
    let mut read = None;
    let mut look = |expr: &IrExpr| {
        let IrExprKind::Local { local_id, name } = &expr.kind else { return };
        if read.is_some() || own.contains(local_id) {
            return;
        }
        if let_go.contains(local_id) {
            read = Some((format!(
                "this `match` arm reads `{name}`, which an earlier arm with a guard took out of a grounded `Option`; native code does not hand such a value to a later arm yet. Give this arm its own pattern for it (`Some({name})`), or run on the interpreter (`corvid run --target interp`)"
            ), expr.span));
        } else if held_before.contains(local_id) && crate::ownership::is_refcounted(&expr.ty) {
            read = Some((format!(
                "this `match` arm reads `{name}`, which holds a value from before the `match` and is bound again by an earlier arm with a guard; native code does not hand such a value to a later arm yet. Give the pattern's value its own name, or run on the interpreter (`corvid run --target interp`)"
            ), expr.span));
        }
    };
    if let Some(guard) = &arm.guard {
        corvid_ir::for_each_subexpr(guard, &mut look);
    }
    corvid_ir::for_each_subexpr(&arm.body, &mut look);
    match read {
        Some((message, span)) => Err(CodegenError::not_supported(message, span)),
        None => Ok(()),
    }
}
