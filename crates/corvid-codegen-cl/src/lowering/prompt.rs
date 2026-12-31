use super::*;

#[derive(Debug)]
enum TemplateSegment<'a> {
    Literal(&'a str),
    Param(usize), // index into the prompt's params
}

fn prompt_constant_arg_text(expr: &IrExpr) -> Option<String> {
    match &expr.kind {
        // A parameter renders as its JSON form (the grammar's rule, and
        // the interpreter's): a String is quoted and escaped.
        IrExprKind::Literal(IrLiteral::String(s)) => Some(serde_json::Value::String(s.clone()).to_string()),
        IrExprKind::Literal(IrLiteral::Int(n)) => Some(n.to_string()),
        IrExprKind::Literal(IrLiteral::Bool(b)) => Some(if *b {
            "true".to_string()
        } else {
            "false".to_string()
        }),
        _ => None,
    }
}

fn render_prompt_constant(
    segments: &[TemplateSegment<'_>],
    args: &[IrExpr],
) -> Option<String> {
    let mut rendered = String::new();
    for seg in segments {
        match seg {
            TemplateSegment::Literal(text) => rendered.push_str(text),
            TemplateSegment::Param(idx) => {
                rendered.push_str(&prompt_constant_arg_text(&args[*idx])?);
            }
        }
    }
    Some(rendered)
}

/// A prompt template's literal and `{param_name}` segments, read through
/// `corvid_ast::prompt_template`, the one reading the checker and the
/// interpreter use. A brace that names no parameter is literal text, so a
/// JSON example in the instructions compiles, as the interpreter runs it.
fn parse_prompt_template<'a>(
    template: &'a str,
    params: &[corvid_ir::IrParam],
    _span: Span,
) -> Result<Vec<TemplateSegment<'a>>, CodegenError> {
    let names: Vec<&str> = params.iter().map(|param| param.name.as_str()).collect();
    Ok(corvid_ast::prompt_template::template_parts(template, &names)
        .into_iter()
        .map(|part| match part {
            corvid_ast::prompt_template::TemplatePart::Text(text) => TemplateSegment::Literal(text),
            corvid_ast::prompt_template::TemplatePart::Param(index) => TemplateSegment::Param(index),
        })
        .collect())
}

pub(super) fn emit_string_const(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    s: &str,
    span: Span,
) -> Result<ClValue, CodegenError> {
    lower_string_literal(builder, module, runtime, s, span)
}

fn emit_stringify_arg(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    arg_value: ClValue,
    arg_ty: &Type,
    span: Span,
) -> Result<ClValue, CodegenError> {
    match arg_ty {
        Type::Grounded(inner) => {
            emit_stringify_arg(builder, module, runtime, arg_value, inner, span)
        }
        Type::String => Ok(arg_value),
        Type::Int => {
            let f = module.declare_func_in_func(runtime.string_from_int, builder.func);
            let call = builder.ins().call(f, &[arg_value]);
            let results: Vec<ClValue> =
                builder.inst_results(call).iter().copied().collect();
            Ok(results[0])
        }
        Type::Bool => {
            let f = module.declare_func_in_func(runtime.string_from_bool, builder.func);
            let call = builder.ins().call(f, &[arg_value]);
            let results: Vec<ClValue> =
                builder.inst_results(call).iter().copied().collect();
            Ok(results[0])
        }
        Type::Float => {
            let f = module.declare_func_in_func(runtime.string_from_float, builder.func);
            let call = builder.ins().call(f, &[arg_value]);
            let results: Vec<ClValue> =
                builder.inst_results(call).iter().copied().collect();
            Ok(results[0])
        }
        other => Err(CodegenError::not_supported(
            format!(
                "prompt argument type `{}` is not yet supported in template interpolation — the native prompt bridge currently supports only Int / Bool / Float / String; Struct / List interpolation is not implemented yet",
                runtime.type_name(&other)
            ),
            span,
        )),
    }
}

fn is_string_like_prompt_arg(ty: &Type) -> bool {
    match ty {
        Type::String => true,
        Type::Grounded(inner) => is_string_like_prompt_arg(inner),
        _ => false,
    }
}

fn emit_citation_text(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    value: ClValue,
    value_ty: &Type,
    span: Span,
) -> Result<(ClValue, bool), CodegenError> {
    match value_ty {
        Type::Grounded(inner) => {
            emit_citation_text(builder, module, runtime, value, inner, span)
        }
        Type::String => Ok((value, true)),
        Type::Int | Type::Bool | Type::Float => {
            let text = emit_stringify_arg(builder, module, runtime, value, value_ty, span)?;
            Ok((text, false))
        }
        other => Err(CodegenError::not_supported(
            format!(
                "`cites ... strictly` for `{}` is not yet supported by native codegen; use Grounded<String> or a scalar grounded context",
                runtime.type_name(&other)
            ),
            span,
        )),
    }
}

/// Whether the answer quotes its cited context: 1 if it does. When it does
/// not, the runtime holds the failure as an outage of kind `Model` where a
/// `try ... else` can take it, and stops the program otherwise.
fn emit_citation_check(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    prompt_name: ClValue,
    context: ClValue,
    response: ClValue,
) -> ClValue {
    let verify_ref = module.declare_func_in_func(runtime.citation_check, builder.func);
    let call = builder.ins().call(verify_ref, &[prompt_name, context, response]);
    builder.inst_results(call)[0]
}

fn emit_concat_chain(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    parts: Vec<(ClValue, bool)>,
    span: Span,
) -> Result<(ClValue, bool), CodegenError> {
    if parts.is_empty() {
        return emit_string_const(builder, module, runtime, "", span).map(|v| (v, false));
    }
    let mut parts = parts.into_iter();
    let (mut acc, mut acc_borrowed) = parts.next().expect("parts not empty");
    let concat_fid = module.declare_func_in_func(runtime.string_concat, builder.func);
    for (next, next_borrowed) in parts {
        let call = builder.ins().call(concat_fid, &[acc, next]);
        let results: Vec<ClValue> =
            builder.inst_results(call).iter().copied().collect();
        let new_acc = results[0];
        if !acc_borrowed {
            emit_release(builder, module, runtime, acc);
        }
        if !next_borrowed {
            emit_release(builder, module, runtime, next);
        }
        acc = new_acc;
        acc_borrowed = false;
    }
    Ok((acc, acc_borrowed))
}

fn emit_grounded_prompt_attestation(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    value: ClValue,
    grounded_ty: &Type,
    prompt_name: &str,
    confidence_val: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    // A grounded `Option` is a heap value holding the option (native
    // grounded option GO-2), so an answer of `None` has an address for its
    // sources: "nothing, according to this source" stays grounded.
    let value = match grounded_ty {
        Type::Grounded(inner) if matches!(**inner, Type::Option(_)) => {
            super::expr::hold_grounded_option(builder, module, runtime, value, inner)?
        }
        _ => value,
    };
    let source_name = emit_string_const(builder, module, runtime, prompt_name, span)?;
    let attest_id = match grounded_ty {
        Type::Grounded(inner) => match inner.as_ref() {
            Type::Int => runtime.grounded_attest_int,
            Type::Bool => runtime.grounded_attest_bool,
            Type::Float => runtime.grounded_attest_float,
            Type::String => runtime.grounded_attest_string,
            // `Grounded<Struct>` reuses the heap-pointer-keyed
            // `pointer_attestations` map at runtime — same storage
            // path as `Grounded<String>`, just keyed on the raw
            // struct pointer rather than a CorvidString descriptor.
            // The decoder from commit 4 produces the struct
            // pointer; the bridge from commit 3 hands it back; this
            // attestation arm pins the source + confidence onto it
            // before the value reaches the agent body.
            // A list is a heap value too, and its sources are kept by its
            // pointer as a record's are: the retrieval that answers with
            // several documents is the common grounded source.
            // An `Option`'s holder is a heap value keyed the same way.
            // So is a map: a lookup table a retrieval answers with.
            Type::Struct(_) | Type::List(_) | Type::Option(_) | Type::Map(_, _) => runtime.grounded_attest_struct,
            other => {
                return Err(CodegenError::not_supported(
                    format!(
                        "prompt grounded return `{}` is not yet supported at the native ABI boundary",
                        runtime.type_name(&other)
                    ),
                    span,
                ))
            }
        },
        _ => unreachable!("grounded prompt attestation requires Grounded<T>"),
    };
    let attest_ref = module.declare_func_in_func(attest_id, builder.func);
    let attest_call = builder.ins().call(attest_ref, &[value, source_name, confidence_val]);
    let attested = builder.inst_results(attest_call)[0];
    emit_release(builder, module, runtime, source_name);
    Ok(attested)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_prompt_call(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    def_id: DefId,
    route_arm: Option<LocalId>,
    // The `adversarial:` prompt this call adjudicates for (see
    // `dup_drop::outage::expand_adversarial`).
    adversarial_of: Option<&str>,
    callee_name: &str,
    args: &[IrExpr],
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    return_ty: &Type,
    span: Span,
) -> Result<ClValue, CodegenError> {
    // Whether the statement after this call tests the outage slot itself
    // (recoverable failures TE-3c); read before lowering any argument.
    let checked = runtime.outage_checked.replace(false);
    let prompt = runtime
        .ir_prompts
        .get(&def_id)
        .cloned()
        .ok_or_else(|| {
            CodegenError::cranelift(
                format!(
                    "prompt `{callee_name}` metadata missing from ir_prompts — declare-pass invariant violated"
                ),
                span,
            )
        })?;

    // A clause native code does not honour is refused by name, never
    // ignored (see `prompt_support`).
    // A call to an `adversarial:` prompt is expanded into its pipeline
    // before lowering; one that reaches here was not.
    if prompt.adversarial.is_some() {
        return Err(CodegenError::not_supported(
            format!("prompt `{}`: an `adversarial` call that was not expanded into its pipeline", prompt.name),
            span,
        ));
    }
    let declared_types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    if let Some(clause) = crate::prompt_support::native_prompt_refusal(&prompt, &declared_types) {
        return Err(CodegenError::not_supported(
            format!("prompt `{}` declares {clause}, which runs on the interpreter tier for now", prompt.name),
            span,
        ));
    }
    // A prompt the model may call functions through: which calls native
    // code builds is decided once, with the driver's check.
    if let Some(why) = crate::prompt_functions_support::prompt_functions_refusal(&prompt, &declared_types) {
        return Err(CodegenError::not_supported(why, span));
    }
    if prompt.params.len() != args.len() {
        return Err(CodegenError::cranelift(
            format!(
                "prompt `{callee_name}` declared with {} param(s) but called with {}",
                prompt.params.len(),
                args.len()
            ),
            span,
        ));
    }

    let pinned_locals = runtime.prompt_pins.get(&span);
    let mut arg_vals: Vec<ClValue> = Vec::with_capacity(args.len());
    // Each grounded argument as passed, before a grounded number is read
    // as its number: its attestation, keyed by this value, holds its
    // confidence (NC-7).
    let mut grounded_args: Vec<ClValue> = Vec::new();
    let outer_temporaries = runtime.return_temporaries.borrow().len();
    for (a, param) in args.iter().zip(&prompt.params) {
        let (v, borrowed) = lower_container_maybe_borrowed(
            builder,
            a,
            current_return_ty,
            env,
            func_ids_by_def,
            module,
            runtime,
        )?;
        // A prompt is shown a grounded number as its number, read here
        // from the heap value, which is kept and released like any other
        // argument (grounded methods GM-4a).
        let held = v;
        if matches!(a.ty, Type::Grounded(_)) {
            grounded_args.push(held);
        }
        let v = if crate::grounded_scalar(&a.ty) {
            super::expr::read_grounded_number(builder, held, super::expr::ungrounded(&a.ty))
        } else {
            held
        };
        // Checked before the model is called (parameter refinements PR-2).
        // In a library a hoisted call's failure is held, and the runtime
        // then never asks the model (LF-3c).
        super::expr::hold_parameter_refinement(builder, module, runtime, &prompt.name, param, v, runtime.outage_plan.holds() && checked, a.span)?;
        let pinned = is_string_like_prompt_arg(&a.ty)
            && matches!(&a.kind, IrExprKind::Local { .. })
            && pinned_locals.is_some_and(|set| {
                matches!(
                    &a.kind,
                    IrExprKind::Local { local_id, .. } if set.contains(local_id)
                )
            });
        arg_vals.push(v);
        if !pinned && is_refcounted_type(&a.ty) {
            if borrowed {
                emit_retain(builder, module, runtime, held);
            }
            runtime.return_temporaries.borrow_mut().push(held);
        }
    }

    // Each argument as the model is shown it: its public JSON text,
    // encoded through the plan the compiler embeds, the form the
    // interpreter renders and records (native scalar boundaries B1b). A
    // `Grounded<T>` argument shows its `T`; a grounded value inside a
    // record or a list is shown with its sources, as the interpreter shows
    // it. An argument is only encoded, so it is asked the encode question.
    // The texts fill the template and are the call's recorded arguments,
    // so both tiers send and trace the same text.
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    let mut arg_json: Vec<ClValue> = Vec::with_capacity(args.len());
    for (arg, value) in args.iter().zip(&arg_vals) {
        // A function is given to the model as a definition, not as data:
        // its trace argument is the interpreter's placeholder.
        if matches!(arg.ty, Type::Function { .. }) {
            let placeholder = super::prompt_functions::trace_placeholder(&arg.ty);
            arg_json.push(emit_string_const(builder, module, runtime, &placeholder, arg.span)?);
            continue;
        }
        let shown = match &arg.ty {
            Type::Grounded(inner) => inner.as_ref(),
            other => other,
        };
        if !super::public_json::native_prompt_argument_type(shown, &types) {
            return Err(CodegenError::not_supported(
                format!(
                    "prompt `{callee_name}` takes a `{}`, which has no native JSON form; use the interpreter tier",
                    runtime.type_name(&shown)
                ),
                arg.span,
            ));
        }
        // A value with no JSON form (a NaN Float) may be held only while
        // encoding, in a hoisted call in a library (LF-2).
        let holds = runtime.outage_plan.holds() && checked;
        if holds {
            super::expr::set_runtime_may_hold(builder, module, runtime, true);
        }
        arg_json.push(super::public_json::lower_shown_to_a_model_encode(builder, module, runtime, shown, *value, arg.span)?);
        if holds {
            super::expr::set_runtime_may_hold(builder, module, runtime, false);
        }
    }

    // A template's text with each placeholder filled by its argument's
    // JSON text; the flag says the caller must not release it.
    let render = |builder: &mut FunctionBuilder, module: &mut ObjectModule, template: &str| -> Result<(ClValue, bool), CodegenError> {
        let segments = parse_prompt_template(template, &prompt.params, span)?;
        if let Some(text) = render_prompt_constant(&segments, args) {
            return Ok((emit_string_const(builder, module, runtime, &text, span)?, false));
        }
        let mut parts: Vec<(ClValue, bool)> = Vec::with_capacity(segments.len());
        for seg in &segments {
            let part = match seg {
                TemplateSegment::Literal(text) => (
                    emit_string_const(builder, module, runtime, text, span)?,
                    false,
                ),
                // An image is sent as an image part; its place in the text
                // reads `[image]`, as on the interpreter.
                TemplateSegment::Param(idx) => match corvid_ir::sent_as(&prompt.params[*idx].ty, &types) {
                    corvid_ir::SentAs::OneImage => (
                        emit_string_const(builder, module, runtime, corvid_ast::prompt_template::IMAGE_IN_TEXT, span)?,
                        false,
                    ),
                    // As many as the value holds, known as the program runs.
                    corvid_ir::SentAs::Images => {
                        let in_text = module.declare_func_in_func(runtime.prompt_images_in_text, builder.func);
                        let call = builder.ins().call(in_text, &[arg_json[*idx]]);
                        (builder.inst_results(call)[0], false)
                    }
                    // The argument's JSON text, released after the call.
                    corvid_ir::SentAs::Text => (arg_json[*idx], true),
                },
            };
            parts.push(part);
        }
        emit_concat_chain(builder, module, runtime, parts, span)
    };
    let (rendered, rendered_borrowed) = render(builder, module, &prompt.template)?;
    // A prompt's `system:`, `user:` and `assistant:` messages, each
    // rendered as the template is and sent as its own role message, as the
    // interpreter sends them.
    let mut message_texts: Vec<(ClValue, bool)> = Vec::with_capacity(prompt.messages.len());
    for message in &prompt.messages {
        message_texts.push(render(builder, module, &message.template)?);
    }
    let roles: Vec<&str> = prompt.messages.iter().map(|message| message.role.as_str()).collect();
    let message_roles = emit_string_const(builder, module, runtime, &serde_json::json!(roles).to_string(), span)?;
    let message_count = builder.ins().iconst(I64, message_texts.len() as i64);
    let messages_ptr = if message_texts.is_empty() {
        builder.ins().iconst(I64, 0)
    } else {
        let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(
            clir::StackSlotKind::ExplicitSlot,
            (message_texts.len() as u32) * 8,
            3,
        ));
        for (index, (text, _)) in message_texts.iter().enumerate() {
            builder.ins().stack_store(*text, slot, (index * 8) as i32);
        }
        builder.ins().stack_addr(I64, slot, 0)
    };

    let prompt_name_val = emit_string_const(builder, module, runtime, &prompt.name, span)?;
    // The model an unconditional `route: _ -> model` names, else the
    // runtime's default; every other clause was refused above.
    // A route with guards: the arm the expansion chose (native prompt
    // routes GR-1), read here to pick the arm's model.
    let arm = match route_arm {
        Some(local) => {
            let (var, _) = env.get(&local).ok_or_else(|| CodegenError::cranelift("route arm local is unbound", span))?;
            Some(builder.use_var(*var))
        }
        None if prompt.route.iter().any(|arm| matches!(arm.pattern, corvid_ir::IrRoutePattern::Guard(_))) => {
            return Err(CodegenError::not_supported(
                format!("prompt `{}`: a route with guards whose arm was not chosen before the call", prompt.name),
                span,
            ));
        }
        None => None,
    };
    // A `rollout` chooses between its variant and its baseline for each
    // call. The runtime makes the choice and records it, as it does for
    // the interpreter; here the answer picks the model's name and, below,
    // that model's sampling.
    let rollout = match &prompt.rollout {
        Some(spec) => {
            let variant = emit_string_const(builder, module, runtime, &spec.variant_name, span)?;
            let baseline = emit_string_const(builder, module, runtime, &spec.baseline_name, span)?;
            let percent = builder.ins().f64const(spec.variant_percent);
            let choose = module.declare_func_in_func(runtime.prompt_rollout_variant, builder.func);
            let call = builder.ins().call(choose, &[prompt_name_val, variant, baseline, percent]);
            let chose_variant = builder.inst_results(call)[0];
            super::expr::emit_outage_stop_unless_checked(builder, module, runtime, checked);
            Some((spec, chose_variant, variant, baseline))
        }
        None => None,
    };
    // A prompt with a `requires:` or an `output_format:` and no route is
    // answered by the cheapest model that qualifies. The runtime selects
    // it and records the selection, as it does for the interpreter. The
    // name it answers is owned here until the prompt call takes it, as it
    // takes every model name.
    let required_output_format = emit_string_const(builder, module, runtime, prompt.output_format_required.as_deref().unwrap_or(""), span)?;
    let by_requirements = if rollout.is_none()
        && prompt.route.is_empty()
        && (prompt.capability_required.is_some() || prompt.output_format_required.is_some())
    {
        let capability = emit_string_const(builder, module, runtime, prompt.capability_required.as_deref().unwrap_or(""), span)?;
        let own_max_tokens = builder.ins().iconst(I64, prompt.max_tokens.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1));
        // Each candidate counts the prompt's images at its own ceiling, so
        // the cheapest model is the cheapest for the whole request.
        let mut images = builder.ins().iconst(I64, 0);
        for (position, param) in prompt.params.iter().enumerate() {
            images = match corvid_ir::sent_as(&param.ty, &types) {
                corvid_ir::SentAs::Text => images,
                corvid_ir::SentAs::OneImage => builder.ins().iadd_imm(images, 1),
                corvid_ir::SentAs::Images => {
                    let count = module.declare_func_in_func(runtime.prompt_images_count, builder.func);
                    let call = builder.ins().call(count, &[arg_json[position]]);
                    let held = builder.inst_results(call)[0];
                    builder.ins().iadd(images, held)
                }
            };
        }
        let select = module.declare_func_in_func(runtime.prompt_select_by_requirements, builder.func);
        let call = builder.ins().call(select, &[prompt_name_val, capability, required_output_format, rendered, own_max_tokens, images]);
        let selected = builder.inst_results(call)[0];
        super::expr::emit_outage_stop_unless_checked(builder, module, runtime, checked);
        Some(selected)
    } else {
        None
    };
    let model_val = match arm {
        _ if rollout.is_some() => {
            let (_, chose_variant, variant, baseline) = rollout.expect("checked above");
            builder.ins().select(chose_variant, variant, baseline)
        }
        _ if by_requirements.is_some() => by_requirements.expect("checked above"),
        Some(arm) => {
            let mut chosen = emit_string_const(builder, module, runtime, "", span)?;
            for (index, route) in prompt.route.iter().enumerate() {
                let name = emit_string_const(builder, module, runtime, &route.model_name, span)?;
                let here = builder.ins().icmp_imm(IntCC::Equal, arm, index as i64);
                chosen = builder.ins().select(here, name, chosen);
            }
            chosen
        }
        None => emit_string_const(builder, module, runtime, crate::prompt_support::native_prompt_model(&prompt).unwrap_or(""), span)?,
    };
    let trace_payload = super::runtime::json_trace_payload(builder, module, runtime, &arg_json, span)?;

    let bridge_return_ty = match return_ty {
        Type::Grounded(inner) => inner.as_ref(),
        other => other,
    };
    // Scalar replies use the four scalar bridges, whose text parsing is
    // the interpreter's for those types. Every other reply (a record, a
    // list, an `Option`, a `Result`, a sum type, a text-held scalar) goes
    // through `corvid_prompt_call_typed`: the model is shown the
    // public-form schema and the reply is read with the public decoder
    // through the embedded plan, as on the interpreter (B1b).
    // Every reply goes through `corvid_prompt_call_typed`, which makes the
    // interpreter's request (the rendered prompt and `reply_schema`'s
    // schema, none for a `String`), reads the reply with the public
    // decoder through the embedded plan, and retries exactly as
    // `with repair N` says.
    // A `Stream<String>` prompt's answer is text that arrives in pieces
    // (native streamed prompts NS-2): the call opens the stream, and a
    // `for` loop reads it.
    // A stream of typed items is asked for as a list of them, and each is
    // decoded through the item type's plan as it completes (NS-4).
    let streams = crate::native_stream_type(return_ty);
    // A stream of typed items answered whole (NS-5c) is decoded as the
    // list of its items, which a stream then hands over one at a time.
    let typed_whole = crate::prompt_support::streamed_whole(&prompt) && corvid_prompt_format::streamed_item(return_ty).is_some();
    let whole_items_ty = crate::native_stream_item(return_ty).map(|item| Type::List(Box::new(item.clone())));
    let reply_ty = match (&whole_items_ty, typed_whole) {
        (Some(list), true) => list,
        _ => crate::native_stream_item(return_ty).unwrap_or(bridge_return_ty),
    };
    // The type the model is asked for: the stream itself, or the value a
    // grounded reply holds.
    let return_ty_shown = if streams { return_ty } else { bridge_return_ty };
    if !super::public_json::native_prompt_reply_type(reply_ty, &types) {
        return Err(CodegenError::not_supported(
            format!(
                "prompt `{callee_name}` returns `{}`, which has no native JSON form; use the interpreter tier",
                runtime.type_name(&reply_ty)
            ),
            span,
        ));
    }
    let types_by_id: std::collections::HashMap<DefId, &corvid_ir::IrType> =
        runtime.ir_types.iter().map(|(k, v)| (*k, v)).collect();
    // What the model is asked for is the one rule every tier reads: a
    // stream of typed items is asked for `{"items": [...]}`.
    let schema_text = match corvid_prompt_format::prompt_reply_schema(return_ty_shown, &types_by_id) {
        Some(schema) => serde_json::to_string(&schema).map_err(|e| {
            CodegenError::cranelift(format!("failed to serialise schema for prompt `{callee_name}` return: {e}"), span)
        })?,
        None => String::new(),
    };
    // `.rodata`: an immortal string, never released.
    let schema_val = emit_string_const(builder, module, runtime, &schema_text, span)?;
    // The name of the type the reply is read as, from the one rule every
    // tier reads; empty when the reply has no schema.
    let reply_type_text = corvid_prompt_format::prompt_reply_type_name(return_ty_shown, &types_by_id).unwrap_or_default();
    let reply_type_val = emit_string_const(builder, module, runtime, &reply_type_text, span)?;
    let repair_attempts = builder.ins().iconst(I64, prompt.repair_attempts.unwrap_or(0) as i64);
    // The prompt's declared cost as exact decimal text, charged when its
    // model's price charges nothing, as the interpreter charges it (exact
    // money XM-2); empty when it declares none.
    // A streamed prompt's declared cost rides its stream's last item,
    // which only a streaming agent's `yield` charges, on both tiers; the
    // call itself charges none.
    let declared_cost_text = if prompt.effect_cost.is_zero() || crate::prompt_support::streamed_whole(&prompt) { String::new() } else { prompt.effect_cost.canonical_text().to_string() };
    let declared_cost = emit_string_const(builder, module, runtime, &declared_cost_text, span)?;
    let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, reply_ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let payload_slot =
        builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8, 3));
    let payload = builder.ins().stack_addr(I64, payload_slot, 0);
    // `with batch` (batch requests BR-5a): the runtime's batch path, with
    // the interpreter's refusals outside a durable job and to a provider
    // with no batch API; never sent as an ordinary call.
    let batch = builder.ins().iconst(I64, i64::from(prompt.batch));
    // Sampling resolved as the interpreter resolves it: the prompt's own
    // settings, then the routed model's declared ones.
    let routed = crate::prompt_support::native_prompt_model(&prompt);
    let model_decl = |name: &str| runtime.ir_models.iter().find(|model| model.name == name);
    let sampling = prompt.sampling(routed.and_then(model_decl));
    let mut temperature = builder.ins().f64const(sampling.temperature.unwrap_or(f64::NAN));
    let mut top_p = builder.ins().f64const(sampling.top_p.unwrap_or(f64::NAN));
    let mut max_tokens = builder.ins().iconst(I64, sampling.max_tokens.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1));
    if let Some(arm) = arm {
        // Each arm's model has its own declared sampling.
        for (index, route) in prompt.route.iter().enumerate() {
            let here = builder.ins().icmp_imm(IntCC::Equal, arm, index as i64);
            let own = prompt.sampling(model_decl(&route.model_name));
            let t = builder.ins().f64const(own.temperature.unwrap_or(f64::NAN));
            let p = builder.ins().f64const(own.top_p.unwrap_or(f64::NAN));
            let m = builder.ins().iconst(I64, own.max_tokens.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1));
            temperature = builder.ins().select(here, t, temperature);
            top_p = builder.ins().select(here, p, top_p);
            max_tokens = builder.ins().select(here, m, max_tokens);
        }
    }
    if let Some((spec, chose_variant, ..)) = rollout {
        let of = |name: &str| prompt.sampling(model_decl(name));
        let (variant, baseline) = (of(&spec.variant_name), of(&spec.baseline_name));
        let t = |s: &corvid_ir::IrSampling| s.temperature.unwrap_or(f64::NAN);
        let p = |s: &corvid_ir::IrSampling| s.top_p.unwrap_or(f64::NAN);
        let m = |s: &corvid_ir::IrSampling| s.max_tokens.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1);
        let (vt, bt) = (builder.ins().f64const(t(&variant)), builder.ins().f64const(t(&baseline)));
        let (vp, bp) = (builder.ins().f64const(p(&variant)), builder.ins().f64const(p(&baseline)));
        let (vm, bm) = (builder.ins().iconst(I64, m(&variant)), builder.ins().iconst(I64, m(&baseline)));
        temperature = builder.ins().select(chose_variant, vt, bt);
        top_p = builder.ins().select(chose_variant, vp, bp);
        max_tokens = builder.ins().select(chose_variant, vm, bm);
    }
    if let Some(selected) = by_requirements {
        // The selected model is known at run time: each declared model's
        // own sampling is chosen by its name.
        let equal = module.declare_func_in_func(runtime.string_eq, builder.func);
        for model in runtime.ir_models.iter() {
            let own = prompt.sampling(Some(model));
            let name = emit_string_const(builder, module, runtime, &model.name, span)?;
            let call = builder.ins().call(equal, &[selected, name]);
            let same = builder.inst_results(call)[0];
            let here = builder.ins().icmp_imm(IntCC::NotEqual, same, 0);
            let t = builder.ins().f64const(own.temperature.unwrap_or(f64::NAN));
            let p = builder.ins().f64const(own.top_p.unwrap_or(f64::NAN));
            let m = builder.ins().iconst(I64, own.max_tokens.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1));
            temperature = builder.ins().select(here, t, temperature);
            top_p = builder.ins().select(here, p, top_p);
            max_tokens = builder.ins().select(here, m, max_tokens);
        }
    }
    // The unconditional route's arm, the first, records its selection as
    // on the interpreter.
    let route_arm = match arm {
        // -3: a rollout chose the model by name, with no arm; the runtime
        // records the selection as the interpreter does.
        _ if rollout.is_some() => builder.ins().iconst(I64, -3),
        // -2: a guarded route where no arm held, which the runtime fails
        // with `NoMatchingRoute`, as the interpreter does.
        Some(arm) => {
            let none = builder.ins().icmp_imm(IntCC::SignedLessThan, arm, 0);
            let no_match = builder.ins().iconst(I64, -2);
            builder.ins().select(none, no_match, arm)
        }
        None => builder.ins().iconst(I64, if routed.is_some() { 0 } else { -1 }),
    };
    let prompt_max_tokens = builder.ins().iconst(I64, prompt.max_tokens.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1));
    let cacheable = builder.ins().iconst(I64, i64::from(prompt.cacheable));
    // `progressive:` stages, each with its model's own sampling, for the
    // runtime to ask in turn.
    let stages_text = if prompt.progressive.is_empty() {
        String::new()
    } else {
        let stages: Vec<serde_json::Value> = prompt
            .progressive
            .iter()
            .map(|stage| {
                let own = prompt.sampling(model_decl(&stage.model_name));
                serde_json::json!({
                    "model": stage.model_name,
                    "threshold": stage.threshold,
                    "temperature": own.temperature,
                    "top_p": own.top_p,
                    "max_tokens": own.max_tokens,
                })
            })
            .collect();
        serde_json::Value::Array(stages).to_string()
    };
    let progressive = emit_string_const(builder, module, runtime, &stages_text, span)?;
    // An answer's confidence is capped by what the prompt declares and, as
    // on the interpreter (`composed_confidence`), by its grounded arguments'
    // own: a progressive prompt's stages compare it (NC-7), and a grounded
    // answer carries it.
    let mut effect_confidence = builder.ins().f64const(prompt.effect_confidence);
    for value in &grounded_args {
        let read = module.declare_func_in_func(runtime.grounded_value_confidence, builder.func);
        let call = builder.ins().call(read, &[*value]);
        let confidence = builder.inst_results(call)[0];
        effect_confidence = builder.ins().fmin(effect_confidence, confidence);
    }
    let adversarial_of = emit_string_const(builder, module, runtime, adversarial_of.unwrap_or(""), span)?;
    // An `ensemble`: its members and the model a disagreement goes to,
    // each with its own sampling, for the runtime to ask and vote on.
    let ensemble_text = match &prompt.ensemble {
        None => String::new(),
        Some(spec) => {
            let member = |name: &str| {
                let own = prompt.sampling(model_decl(name));
                serde_json::json!({ "model": name, "temperature": own.temperature, "top_p": own.top_p, "max_tokens": own.max_tokens })
            };
            serde_json::json!({
                "members": spec.models.iter().map(|model| member(&model.name)).collect::<Vec<_>>(),
                "weighted": spec.weighting.is_some(),
                "escalation": spec.disagreement_escalation.as_ref().map(|model| member(&model.name)),
            })
            .to_string()
        }
    };
    let ensemble = emit_string_const(builder, module, runtime, &ensemble_text, span)?;
    let calibrated = builder.ins().iconst(I64, i64::from(prompt.calibrated));
    // A conversation: which argument is its history, and each declared
    // model's context window, which the runtime fits the conversation to.
    let history_arg = builder.ins().iconst(I64, prompt.history_param.and_then(|index| i64::try_from(index).ok()).unwrap_or(-1));
    let windows: serde_json::Map<String, serde_json::Value> = runtime
        .ir_models
        .iter()
        .filter_map(|model| model.context_window.map(|window| (model.name.clone(), serde_json::json!(window))))
        .collect();
    let windows_text = if windows.is_empty() { String::new() } else { serde_json::Value::Object(windows).to_string() };
    let context_windows = emit_string_const(builder, module, runtime, &windows_text, span)?;
    // A judge's guard is the runtime's to run, after each decoded answer.
    let (criteria, floor) = prompt.judged_guard.as_ref().map_or(("", f64::NAN), |(criteria, min)| (criteria.as_str(), *min));
    let judge_criteria = emit_string_const(builder, module, runtime, criteria, span)?;
    let judge_min = builder.ins().f64const(floor);
    // `with provider_cache`: the end of the prompt's fixed text, read from
    // the declaration as the interpreter reads it.
    let cache_prefix = match prompt.provider_cache_point() {
        None => -1,
        Some(corvid_ir::IrCachePoint::AfterPrefix { bytes }) => i64::try_from(bytes).unwrap_or(-1),
        // -2: after the prompt's `system:` messages.
        Some(corvid_ir::IrCachePoint::AfterSystem) => -2,
    };
    let cache_prefix_bytes = builder.ins().iconst(I64, cache_prefix);
    // `with min_confidence`: the floor a streamed answer is held to, NaN
    // for none.
    let min_confidence = builder.ins().f64const(prompt.min_confidence.unwrap_or(f64::NAN));
    // A streamed prompt answered whole (NS-5) makes the ordinary call,
    // which also reports the answer's confidence and tokens here.
    let whole_stream = streams && crate::prompt_support::streamed_whole(&prompt);
    let facts_slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 16, 3));
    // A grounded answer is attested with the confidence the call reports,
    // as the interpreter grounds it; the slot starts at the cap, which a
    // path that reports nothing leaves in place.
    let grounded_answer = matches!(return_ty, Type::Grounded(_));
    let answer_facts = if whole_stream || grounded_answer {
        let zero = builder.ins().f64const(0.0);
        builder.ins().stack_store(effect_confidence, facts_slot, 0);
        builder.ins().stack_store(zero, facts_slot, 8);
        builder.ins().stack_addr(I64, facts_slot, 0)
    } else {
        builder.ins().iconst(I64, 0)
    };
    // `escalate_to`: the stronger model an answer below the floor is
    // handed to, with its own sampling.
    let escalate_text = match prompt.escalate_to.as_deref().filter(|_| whole_stream) {
        None => String::new(),
        Some(name) => {
            let own = prompt.sampling(model_decl(name));
            serde_json::json!({ "model": name, "temperature": own.temperature, "top_p": own.top_p, "max_tokens": own.max_tokens }).to_string()
        }
    };
    let escalate = emit_string_const(builder, module, runtime, &escalate_text, span)?;
    let items_answer = builder.ins().iconst(I64, i64::from(typed_whole));
    // The image parameters, by position and name, for the runtime to send
    // as image parts and name in a refusal.
    let image_params: Vec<(usize, &str)> = prompt
        .params
        .iter()
        .enumerate()
        .filter(|(_, param)| corvid_ir::sent_as(&param.ty, &types) != corvid_ir::SentAs::Text)
        .map(|(position, param)| (position, param.name.as_str()))
        .collect();
    let image_params = emit_string_const(
        builder,
        module,
        runtime,
        &if image_params.is_empty() { String::new() } else { serde_json::json!(image_params).to_string() },
        span,
    )?;
    if streams && !whole_stream {
        let open = module.declare_func_in_func(runtime.prompt_stream_open, builder.func);
        let call = builder.ins().call(
            open,
            &[
                prompt_name_val,
                rendered,
                model_val,
                trace_payload.type_tags,
                trace_payload.count,
                trace_payload.values_ptr,
                temperature,
                top_p,
                max_tokens,
                prompt_max_tokens,
                min_confidence,
                effect_confidence,
                cache_prefix_bytes,
                message_roles,
                message_count,
                messages_ptr,
                history_arg,
                context_windows,
                schema_val,
                reply_type_val,
                plan,
                plan_len,
                table,
                image_params,
            ],
        );
        let stream = builder.inst_results(call)[0];
        builder.ins().stack_store(stream, payload_slot, 0);
    } else {
    let (function_table, function_count) =
        super::prompt_functions::lower_table(builder, module, runtime, &prompt, &arg_vals, span)?;
    // Where the call is written: a function-calling prompt's conversation
    // is named by it in a durable job's journal, as on the interpreter.
    let call_start = builder.ins().iconst(I64, span.start as i64);
    let call_end = builder.ins().iconst(I64, span.end as i64);
    // And the lines that show it, for a failure nothing catches.
    let (place, place_len) = super::runtime_call::emit_call_place(builder, module, runtime, span)?;
    let bridge_ref = module.declare_func_in_func(runtime.prompt_call_typed, builder.func);
    builder.ins().call(
        bridge_ref,
        &[
            prompt_name_val,
            rendered,
            model_val,
            trace_payload.type_tags,
            trace_payload.count,
            trace_payload.values_ptr,
            schema_val,
            reply_type_val,
            repair_attempts,
            declared_cost,
            plan,
            plan_len,
            table,
            payload,
            batch,
            temperature,
            top_p,
            max_tokens,
            route_arm,
            prompt_max_tokens,
            cacheable,
            judge_criteria,
            judge_min,
            cache_prefix_bytes,
            required_output_format,
            progressive,
            effect_confidence,
            adversarial_of,
            ensemble,
            calibrated,
            message_roles,
            message_count,
            messages_ptr,
            history_arg,
            context_windows,
            answer_facts,
            escalate,
            min_confidence,
            items_answer,
            function_table,
            function_count,
            call_start,
            call_end,
            place,
            place_len,
            image_params,
        ],
    );
    }
    for (text, borrowed) in message_texts {
        if !borrowed {
            emit_release(builder, module, runtime, text);
        }
    }
    super::expr::emit_outage_stop_unless_checked(builder, module, runtime, checked);
    let bits = builder.ins().stack_load(I64, payload_slot, 0);
    let result_value = match cl_type_for(reply_ty, span)? {
        // The answer, held to its limits and wrapped as a stream of one
        // item; a failed call's empty answer makes an empty stream.
        _ if typed_whole => {
            let confidence = builder.ins().stack_load(F64, facts_slot, 0);
            let tokens = builder.ins().stack_load(F64, facts_slot, 8);
            let item_counted = crate::native_stream_item(return_ty).is_some_and(is_refcounted_type);
            let counted = builder.ins().iconst(I64, i64::from(item_counted));
            let wrap = module.declare_func_in_func(runtime.stream_of_items, builder.func);
            let call = builder.ins().call(wrap, &[prompt_name_val, bits, counted, confidence, tokens, prompt_max_tokens, min_confidence]);
            builder.inst_results(call)[0]
        }
        _ if whole_stream => {
            let confidence = builder.ins().stack_load(F64, facts_slot, 0);
            let tokens = builder.ins().stack_load(F64, facts_slot, 8);
            let wrap = module.declare_func_in_func(runtime.stream_of_answer, builder.func);
            let call = builder.ins().call(wrap, &[prompt_name_val, bits, confidence, tokens, prompt_max_tokens, min_confidence]);
            builder.inst_results(call)[0]
        }
        // The stream object, whatever its items are.
        _ if streams => bits,
        I8 => builder.ins().ireduce(I8, bits),
        F64 => builder.ins().bitcast(F64, MemFlags::new(), bits),
        _ => bits,
    };
    let result_vals = [result_value];

    // On a held outage the reply is zero bits, which name no text to
    // check or value to attest: the unwinding path skips both.
    let skip_on_outage = |builder: &mut FunctionBuilder, module: &mut ObjectModule| {
        let pending = module.declare_func_in_func(runtime.outage_pending, builder.func);
        let pending = builder.ins().call(pending, &[]);
        builder.inst_results(pending)[0]
    };
    // The answer leaves the check through `join`'s parameter: an answer
    // that cites nothing is released there and leaves as zero bits, as an
    // outage the bridge held leaves it, so unwinding reads no live value.
    let mut result_vals = result_vals;
    let citation_join = if checked && prompt.cites_strictly_param.is_some() {
        let pending = skip_on_outage(builder, module);
        let check = builder.create_block();
        let join = builder.create_block();
        let answer_ty = builder.func.dfg.value_type(result_vals[0]);
        let kept = builder.append_block_param(join, answer_ty);
        builder.ins().brif(pending, join, &[result_vals[0].into()], check, &[]);
        builder.switch_to_block(check);
        builder.seal_block(check);
        Some((join, kept))
    } else {
        None
    };
    if let Some(param_idx) = prompt.cites_strictly_param {
        let (context_text, context_borrowed) = emit_citation_text(
            builder,
            module,
            runtime,
            arg_vals[param_idx],
            &args[param_idx].ty,
            span,
        )?;
        let (response_text, response_borrowed) = emit_citation_text(
            builder,
            module,
            runtime,
            result_vals[0],
            bridge_return_ty,
            span,
        )?;
        let cited = emit_citation_check(
            builder,
            module,
            runtime,
            prompt_name_val,
            context_text,
            response_text,
        );
        if !context_borrowed {
            emit_release(builder, module, runtime, context_text);
        }
        if !response_borrowed {
            emit_release(builder, module, runtime, response_text);
        }
        if let Some((join, _)) = citation_join {
            let uncited = builder.create_block();
            builder.ins().brif(cited, join, &[result_vals[0].into()], uncited, &[]);
            builder.switch_to_block(uncited);
            builder.seal_block(uncited);
            if is_refcounted_type(bridge_return_ty) {
                emit_release(builder, module, runtime, result_vals[0]);
            }
            let answer_ty = builder.func.dfg.value_type(result_vals[0]);
            let nothing = if answer_ty == F64 { builder.ins().f64const(0.0) } else { builder.ins().iconst(answer_ty, 0) };
            builder.ins().jump(join, &[nothing.into()]);
        }
    }
    if let Some((join, kept)) = citation_join {
        builder.switch_to_block(join);
        builder.seal_block(join);
        result_vals = [kept];
    }

    emit_release(builder, module, runtime, prompt_name_val);
    if !rendered_borrowed {
        emit_release(builder, module, runtime, rendered);
    }
    emit_release(builder, module, runtime, model_val);
    emit_release(builder, module, runtime, trace_payload.type_tags);
    for text in arg_json {
        emit_release(builder, module, runtime, text);
    }

    for value in runtime.return_temporaries.borrow_mut().drain(outer_temporaries..).rev() {
        emit_release(builder, module, runtime, value);
    }

    if matches!(return_ty, Type::Grounded(_)) {
        let answer_confidence = builder.ins().stack_load(F64, facts_slot, 0);
        if !checked {
            return emit_grounded_prompt_attestation(
                builder,
                module,
                runtime,
                result_vals[0],
                return_ty,
                &prompt.name,
                answer_confidence,
                span,
            );
        }
        let pending = skip_on_outage(builder, module);
        let attest = builder.create_block();
        let done = builder.create_block();
        let result = builder.append_block_param(done, cl_type_for(return_ty, span)?);
        // No grounded number is made for a call that failed.
        let unattested = if crate::grounded_scalar(return_ty) { builder.ins().iconst(I64, 0) } else { result_vals[0] };
        builder.ins().brif(pending, done, &[unattested.into()], attest, &[]);
        builder.switch_to_block(attest);
        builder.seal_block(attest);
        let attested = emit_grounded_prompt_attestation(
            builder,
            module,
            runtime,
            result_vals[0],
            return_ty,
            &prompt.name,
            answer_confidence,
            span,
        )?;
        builder.ins().jump(done, &[attested.into()]);
        builder.switch_to_block(done);
        builder.seal_block(done);
        return Ok(result);
    }
    Ok(result_vals[0])
}


