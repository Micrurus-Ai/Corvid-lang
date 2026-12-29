use super::*;

/// Mangle a user agent's name into a link-safe symbol. Prevents
/// collisions with C runtime symbols (`main`, `printf`, `malloc`, ...).
///
/// Include the agent's `DefId` in the symbol because methods
/// declared inside `extend T:` blocks share their unmangled names
/// across types (`Order.total`, `Line.total` both get the AST name
/// `total`). Including the DefId disambiguates without changing the
/// emitted object file's user-visible behavior: these symbols are
/// internal-only (`Linkage::Local`) so the suffix never leaks into a
/// public API.
pub(super) fn mangle_agent_symbol(user_name: &str, def_id: DefId) -> String {
    format!("corvid_agent_{user_name}_{}", def_id.0)
}

pub(super) fn define_extern_c_wrapper(
    module: &mut ObjectModule,
    agent: &IrAgent,
    inner_func_id: FuncId,
    runtime: &RuntimeFuncs,
) -> Result<(), CodegenError> {
    let Some(IrExternAbi::C) = agent.extern_abi else {
        return Ok(());
    };
    // No secret crosses a library's boundary, in a record field either:
    // a host would receive the text.
    let types_by_id: HashMap<DefId, &corvid_ir::IrType> = runtime.ir_types.iter().map(|(id, ty)| (*id, ty)).collect();
    if let Some(span) = agent
        .params
        .iter()
        .find(|p| corvid_ir::holds_secret(&p.ty, &types_by_id))
        .map(|p| p.span)
        .or_else(|| corvid_ir::holds_secret(&agent.return_ty, &types_by_id).then_some(agent.span))
    {
        return Err(CodegenError::not_supported(
            format!(
                "extern-c agent `{}` takes or returns a `Secret`, and no secret crosses a library's boundary; keep the secret inside the library",
                agent.name
            ),
            span,
        ));
    }

    let mut sig = module.make_signature();
    for param in &agent.params {
        sig.params
            .push(AbiParam::new(extern_c_abi_type(&param.ty, param.span)?));
    }
    let grounded_return_inner = grounded_extern_c_return_inner(&agent.return_ty);
    if grounded_return_inner.is_some() {
        sig.params.push(AbiParam::new(I64));
    }
    sig.params.push(AbiParam::new(I64));
    if !matches!(agent.return_ty, Type::Nothing) {
        sig.returns.push(AbiParam::new(extern_c_abi_type(
            &agent.return_ty,
            agent.span,
        )?));
    }

    let wrapper_id = module
        .declare_function(&agent.name, Linkage::Export, &sig)
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare extern-c wrapper `{}`: {e}", agent.name),
                agent.span,
            )
        })?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(
        UserFuncName::user(0, wrapper_id.as_u32()),
        module
            .declarations()
            .get_function_decl(wrapper_id)
            .signature
            .clone(),
    );

    let mut builder_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);

        // One call at a time: a host may call from many threads, and the
        // native heap is single-threaded (library failures LF-0).
        let enter_ref = module.declare_func_in_func(runtime.library_enter, builder.func);
        builder.ins().call(enter_ref, &[]);

        // A library's runtime starts at its first call, built from the
        // declarations `corvid_library_declare` installs; a host may call
        // this symbol directly, so the wrapper installs them first too.
        if let Some(declare) = runtime.library_declare {
            let declare_ref = module.declare_func_in_func(declare, builder.func);
            builder.ins().call(declare_ref, &[]);
        }
        let embed_init_ref = module.declare_func_in_func(runtime.runtime_embed_init, builder.func);
        let started = builder.ins().call(embed_init_ref, &[]);
        let refused = builder.inst_results(started)[0];
        // A refused configuration: the agent never runs, and the host
        // reads why with `corvid_last_failure` (LF-2c).
        let refused_block = builder.create_block();
        let running_block = builder.create_block();
        builder.ins().brif(refused, refused_block, &[], running_block, &[]);
        builder.switch_to_block(refused_block);
        builder.seal_block(refused_block);
        emit_zero_return(&mut builder, module, runtime, agent)?;
        builder.switch_to_block(running_block);
        builder.seal_block(running_block);
        // A `Float` the host passed that is not a finite number: the agent
        // never runs, and the host reads why with `corvid_last_failure`.
        // Every `Float` a program holds is finite, and a raw double is the
        // one way left for NaN or an infinity to come in.
        for (idx, param) in agent.params.iter().enumerate() {
            if param.ty != Type::Float {
                continue;
            }
            let raw = builder.block_params(entry)[idx];
            // `x - x` is NaN exactly when `x` is NaN or an infinity.
            let difference = builder.ins().fsub(raw, raw);
            let finite = builder.ins().fcmp(FloatCC::Ordered, difference, difference);
            let refused_block = builder.create_block();
            let finite_block = builder.create_block();
            builder.ins().brif(finite, finite_block, &[], refused_block, &[]);
            builder.switch_to_block(refused_block);
            builder.seal_block(refused_block);
            let slot = format!("`{}` of `{}`", param.name, agent.name);
            let slot = super::prompt::emit_string_const(&mut builder, module, runtime, &slot, param.span)?;
            let refuse = module.declare_func_in_func(runtime.library_float_argument_refused, builder.func);
            builder.ins().call(refuse, &[raw, slot]);
            emit_release(&mut builder, module, runtime, slot);
            emit_zero_return(&mut builder, module, runtime, agent)?;
            builder.switch_to_block(finite_block);
            builder.seal_block(finite_block);
        }
        let begin_observation_ref =
            module.declare_func_in_func(runtime.begin_direct_observation, builder.func);
        // An agent with a `@budget` passes it as its exact decimal text, a
        // string literal (exact money XM-2); one without passes no bound.
        match agent.cost_budget {
            Some(budget) => {
                let begin_budgeted = module.declare_func_in_func(runtime.begin_direct_observation_budgeted, builder.func);
                let text = super::prompt::emit_string_const(&mut builder, module, runtime, &budget.canonical_text(), agent.span)?;
                builder.ins().call(begin_budgeted, &[text]);
            }
            None => {
                let no_bound = builder.ins().f64const(f64::NAN);
                builder.ins().call(begin_observation_ref, &[no_bound]);
            }
        }

        let mut call_args = Vec::with_capacity(agent.params.len());
        let mut converted_string_params = Vec::new();
        let mut converted_struct_params = Vec::new();
        for (idx, param) in agent.params.iter().enumerate() {
            let raw = builder.block_params(entry)[idx];
            match &param.ty {
                Type::String => {
                    let from_cstr_ref =
                        module.declare_func_in_func(runtime.string_from_cstr, builder.func);
                    let call = builder.ins().call(from_cstr_ref, &[raw]);
                    let value = builder.inst_results(call)[0];
                    call_args.push(value);
                    converted_string_params.push(value);
                }
                // A record argument: the C caller's `const char*` JSON in
                // the public form (the JSON a route takes), decoded by the
                // embedded plan. A buffer that is not one traps, so the
                // caller sees an honest abort rather than a later crash.
                // The contract is in docs/reference/exported-abi.md.
                ty if ty.crosses_c_abi_as_json() => {
                    let from_cstr_ref =
                        module.declare_func_in_func(runtime.string_from_cstr, builder.func);
                    let from_cstr_call = builder.ins().call(from_cstr_ref, &[raw]);
                    let json_str = builder.inst_results(from_cstr_call)[0];
                    let struct_ptr = lower_json_decode_or_trap(&mut builder, module, runtime, ty, json_str, param.span)?;
                    emit_release(&mut builder, module, runtime, json_str);
                    call_args.push(struct_ptr);
                    converted_struct_params.push(struct_ptr);
                }
                _ => call_args.push(raw),
            }
        }

        let inner_ref = module.declare_func_in_func(inner_func_id, builder.func);
        let call = builder.ins().call(inner_ref, &call_args);
        if runtime.outage_plan.catches && !runtime.outage_plan.library {
            // An outage nothing in the program caught stops the program,
            // as native code always stopped at the failing call.
            let stop = module.declare_func_in_func(runtime.outage_stop_if_pending, builder.func);
            builder.ins().call(stop, &[]);
        }
        let results: Vec<ClValue> = builder.inst_results(call).iter().copied().collect();
        let grounded_handle_ptr =
            grounded_return_inner.map(|_| builder.block_params(entry)[agent.params.len()]);
        let observation_handle_ptr = builder.block_params(entry)
            [agent.params.len() + grounded_return_inner.map(|_| 1).unwrap_or(0)];
        let finish_observation_ref =
            module.declare_func_in_func(runtime.finish_direct_observation, builder.func);
        builder
            .ins()
            .call(finish_observation_ref, &[observation_handle_ptr]);

        if runtime.outage_plan.library {
            // A failure the agent unwound with is the host's call status
            // (library failures LF-1): its result is zero bits, so return
            // zero without converting it; the catalog maps the failure.
            let failed_ref = module.declare_func_in_func(runtime.library_failed, builder.func);
            let failed_call = builder.ins().call(failed_ref, &[]);
            let failed = builder.inst_results(failed_call)[0];
            let failed_block = builder.create_block();
            let finished_block = builder.create_block();
            builder.ins().brif(failed, failed_block, &[], finished_block, &[]);
            builder.switch_to_block(failed_block);
            builder.seal_block(failed_block);
            emit_zero_return(&mut builder, module, runtime, agent)?;
            builder.switch_to_block(finished_block);
            builder.seal_block(finished_block);
        }

        match &agent.return_ty {
            Type::Nothing => {
                if !results.is_empty() {
                    return Err(CodegenError::cranelift(
                        format!(
                            "extern-c wrapper `{}` expected no result, got {} value(s)",
                            agent.name,
                            results.len()
                        ),
                        agent.span,
                    ));
                }
                emit_library_leave(&mut builder, module, runtime);
                builder.ins().return_(&[]);
            }
            Type::String => {
                let result = *results.first().ok_or_else(|| {
                    CodegenError::cranelift(
                        format!(
                            "extern-c wrapper `{}` expected one String result, got {}",
                            agent.name,
                            results.len()
                        ),
                        agent.span,
                    )
                })?;
                let into_cstr_ref =
                    module.declare_func_in_func(runtime.string_into_cstr, builder.func);
                let converted = builder.ins().call(into_cstr_ref, &[result]);
                let converted_value = builder.inst_results(converted)[0];
                emit_library_leave(&mut builder, module, runtime);
                builder.ins().return_(&[converted_value]);
            }
            Type::Grounded(inner) if matches!(&**inner, Type::String) => {
                let result = *results.first().ok_or_else(|| {
                    CodegenError::cranelift(
                        format!(
                            "extern-c wrapper `{}` expected one grounded String result, got {}",
                            agent.name,
                            results.len()
                        ),
                        agent.span,
                    )
                })?;
                let capture_ref = module
                    .declare_func_in_func(runtime.grounded_capture_string_handle, builder.func);
                let capture_call = builder.ins().call(capture_ref, &[result]);
                let handle = builder.inst_results(capture_call)[0];
                emit_grounded_handle_store(&mut builder, grounded_handle_ptr, handle);
                let into_cstr_ref =
                    module.declare_func_in_func(runtime.string_into_cstr, builder.func);
                let converted = builder.ins().call(into_cstr_ref, &[result]);
                let converted_value = builder.inst_results(converted)[0];
                emit_library_leave(&mut builder, module, runtime);
                builder.ins().return_(&[converted_value]);
            }
            // A grounded number leaves as its number, with a handle to its
            // own sources, found from its pointer (grounded methods GM-4a).
            Type::Grounded(inner) => {
                let result = *results.first().ok_or_else(|| {
                    CodegenError::cranelift(
                        format!(
                            "extern-c wrapper `{}` expected one grounded result, got {}",
                            agent.name,
                            results.len()
                        ),
                        agent.span,
                    )
                })?;
                let capture_ref = module
                    .declare_func_in_func(runtime.grounded_capture_pointer_handle, builder.func);
                let capture_call = builder.ins().call(capture_ref, &[result]);
                let handle = builder.inst_results(capture_call)[0];
                emit_grounded_handle_store(&mut builder, grounded_handle_ptr, handle);
                let returned = if crate::grounded_scalar(&agent.return_ty) {
                    super::expr::take_grounded_number(&mut builder, module, runtime, result, inner)
                } else {
                    result
                };
                emit_library_leave(&mut builder, module, runtime);
                builder.ins().return_(&[returned]);
            }
            // A record result leaves as an owned `const char*` holding its
            // public JSON form, through the embedded plan: the JSON a
            // route returns and `corvid run` prints. The caller frees it
            // with `corvid_free_string`.
            ty if ty.crosses_c_abi_as_json() => {
                let result = *results.first().ok_or_else(|| {
                    CodegenError::cranelift(
                        format!(
                            "extern-c wrapper `{}` expected one struct result, got {}",
                            agent.name,
                            results.len()
                        ),
                        agent.span,
                    )
                })?;
                let json_str = lower_json_encode(&mut builder, module, runtime, ty, result, agent.span)?;

                let into_cstr_ref =
                    module.declare_func_in_func(runtime.string_into_cstr, builder.func);
                let into_cstr_call = builder.ins().call(into_cstr_ref, &[json_str]);
                let cstr = builder.inst_results(into_cstr_call)[0];

                emit_release(&mut builder, module, runtime, result);
                emit_library_leave(&mut builder, module, runtime);
                builder.ins().return_(&[cstr]);
            }
            _ => {
                let result = *results.first().ok_or_else(|| {
                    CodegenError::cranelift(
                        format!(
                            "extern-c wrapper `{}` expected one scalar result, got {}",
                            agent.name,
                            results.len()
                        ),
                        agent.span,
                    )
                })?;
                emit_library_leave(&mut builder, module, runtime);
                builder.ins().return_(&[result]);
            }
        }

        builder.finalize();
    }

    define_function_with_stack_maps(
        module,
        wrapper_id,
        &mut ctx,
        runtime,
        agent.span,
        &format!("extern-c wrapper `{}`", agent.name),
    )?;
    Ok(())
}

/// Let the next call into the library in, just before an exported
/// agent's wrapper returns, after its result is converted.
/// Leave the library and return zero bits, the result of a call that
/// failed: the host reads the failure as the call's status, or with
/// `corvid_last_failure` (LF-1, LF-2c).
fn emit_zero_return(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    agent: &IrAgent,
) -> Result<(), CodegenError> {
    emit_library_leave(builder, module, runtime);
    match &agent.return_ty {
        Type::Nothing => {
            builder.ins().return_(&[]);
        }
        ty => {
            let zero = match extern_c_abi_type(ty, agent.span)? {
                F64 => builder.ins().f64const(0.0),
                other => builder.ins().iconst(other, 0),
            };
            builder.ins().return_(&[zero]);
        }
    }
    Ok(())
}

fn emit_library_leave(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let leave_ref = module.declare_func_in_func(runtime.library_leave, builder.func);
    builder.ins().call(leave_ref, &[]);
}

pub(super) fn reject_unsupported_types(agent: &IrAgent) -> Result<(), CodegenError> {
    for p in &agent.params {
        cl_type_for(&p.ty, p.span).map_err(|_| {
            CodegenError::not_supported(
                format!(
                    "parameter `{}: {}` — this native lowering path supports scalar and refcounted values here",
                    p.name,
                    p.ty.display_name()
                ),
                p.span,
            )
        })?;
    }
    if !matches!(agent.return_ty, Type::Nothing) {
        cl_type_for(&agent.return_ty, agent.span).map_err(|_| {
            CodegenError::not_supported(
                format!(
                    "agent `{}` returns `{}` — this native lowering path supports scalar and refcounted returns here",
                    agent.name,
                    agent.return_ty.display_name()
                ),
                agent.span,
            )
        })?;
    }
    Ok(())
}

fn extern_c_abi_type(ty: &Type, span: Span) -> Result<clir::Type, CodegenError> {
    match ty {
        Type::Int => Ok(I64),
        Type::Float => Ok(F64),
        Type::Bool => Ok(I8),
        Type::String => Ok(I64),
        // Slice 33Q8: struct boundaries travel the C ABI as
        // `*const c_char` (param) or `*mut c_char` (return) JSON
        // buffers, decoded/encoded by the per-DefId routines that
        // 20n-C already shipped for internal sites. Both are I64-
        // shaped on the wire.
        ty if ty.crosses_c_abi_as_json() => Ok(I64),
        Type::Grounded(inner) => extern_c_abi_type(inner, span),
        Type::Tainted(inner) | Type::Uncertain(inner) => extern_c_abi_type(inner, span),
        Type::Nothing => Err(CodegenError::cranelift(
            "`Nothing` is only valid as an extern-c return type",
            span,
        )),
        other => Err(CodegenError::not_supported(
            format!(
                "extern-c wrapper lowering does not support `{}` at this ABI boundary",
                other.display_name()
            ),
            span,
        )),
    }
}

fn grounded_extern_c_return_inner(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Grounded(inner) => Some(inner.as_ref()),
        _ => None,
    }
}

fn emit_grounded_handle_store(
    builder: &mut FunctionBuilder,
    grounded_handle_ptr: Option<ClValue>,
    handle: ClValue,
) {
    let Some(out_ptr) = grounded_handle_ptr else {
        return;
    };
    let zero = builder.ins().iconst(I64, 0);
    let is_non_null = builder.ins().icmp(IntCC::NotEqual, out_ptr, zero);
    let write_b = builder.create_block();
    let done_b = builder.create_block();
    builder.ins().brif(is_non_null, write_b, &[], done_b, &[]);
    builder.switch_to_block(write_b);
    builder.seal_block(write_b);
    builder.ins().store(
        cranelift_codegen::ir::MemFlags::trusted(),
        handle,
        out_ptr,
        0,
    );
    builder.ins().jump(done_b, &[]);
    builder.switch_to_block(done_b);
    builder.seal_block(done_b);
}

/// Map a Corvid `Type` to the Cranelift IR type width we compile it to.
/// `Int` -> `I64`, `Bool` -> `I8`. Everything else raises
/// `CodegenError::NotSupported` with a descriptive feature boundary.
pub(crate) fn cl_type_for(ty: &Type, span: Span) -> Result<clir::Type, CodegenError> {
    match ty {
        // Native local models NL-1 — a tensor is a pointer to the
        // runtime's object.
        // NL-3b — an embedding is held as the runtime's tensor object.
        Type::Tensor { .. } | Type::Embedding(_) => Ok(I64),
        Type::Segment | Type::ModelOutputs(_) => Err(CodegenError::not_supported(crate::map_support::NATIVE_TENSOR_REQUIREMENTS, span)),
        Type::Map(_, _) if crate::native_string_map(ty) => Ok(I64),
        Type::Map(_, _) => Err(CodegenError::not_supported(
            crate::native_map_refusal(ty, &|ty| ty.display_name()),
            span,
        )),
        Type::Int => Ok(I64),
        Type::Bool => Ok(I8),
        Type::Float => Ok(F64),
        Type::String => Ok(I64),
        Type::Struct(_) => Ok(I64),
        // Compile-time-only wrapper: native width is the inner's.
        Type::Tainted(inner) | Type::Uncertain(inner) => cl_type_for(inner, span),
        // Imported structs are refcounted heap handles exactly like
        // file-local structs (width I64). Their field layout now lives in
        // the merged `ir.types` table under the same cross-module-remapped
        // DefId the type carries (see corvid-ir slice G0-1), so the
        // construction / field-access / glue machinery resolves them the
        // same way it resolves local structs.
        Type::ImportedStruct(_) => Ok(I64),
        Type::List(_) => Ok(I64),
        Type::Weak(_, _) => Ok(I64),
        Type::Result(_, _) if is_native_result_type(ty) => Ok(I64),
        Type::Option(_) if is_native_option_expr_type(ty) => Ok(I64),
        // A grounded number is a heap value holding the number, so its
        // sources are found from its pointer (grounded methods GM-4a).
        ty if crate::grounded_scalar(ty) => Ok(I64),
        Type::Grounded(inner) => cl_type_for(inner, span),
        Type::Partial(_) => Err(CodegenError::not_supported(
            "`Partial<T>` - progressive structured lowering is interpreter-only until native tagged field-state layout lands",
            span,
        )),
        Type::ResumeToken(_) => Err(CodegenError::not_supported(
            "`ResumeToken<T>` - stream resumption is interpreter-only until native stream handles land",
            span,
        )),
        // Native streamed prompts NS-2, NS-4: a stream of text or of
        // typed items is the runtime's own object.
        Type::Stream(_) if crate::native_stream_type(ty) => Ok(I64),
        Type::Stream(_) => Err(CodegenError::not_supported(
            "this `Stream<T>` - a stream of partial snapshots, of streams, or of grounded or untrusted items runs on the interpreter for now",
            span,
        )),
        Type::Nothing => Err(CodegenError::not_supported(
            "`Nothing` — use a bare `return` instead",
            span,
        )),
        Type::Function { .. } if crate::native_function_type(ty, NativeTypeQuestion::Lowering) => Ok(I64),
        Type::Function { .. } => Err(CodegenError::not_supported(
            "function types as values — first-class callables are not implemented in native codegen yet",
            span,
        )),
        Type::Result(_, _) => Err(CodegenError::not_supported(
            "`Result<T, E>` — native tagged-union lowering is not implemented yet; use the interpreter tier (`corvid run --target interpreter`) until then",
            span,
        )),
        Type::Option(_) => Err(CodegenError::not_supported(
            "`Option<T>` — native codegen currently supports nullable-pointer `Option<T>` when `T` is refcounted plus wide scalar `Option<Int|Bool|Float>`; other payload shapes still need the interpreter tier",
            span,
        )),
        Type::RouteParams(_) => Err(CodegenError::not_supported(
            "`route path params` - native HTTP route lowering lands in the backend-runtime slices",
            span,
        )),
        Type::TraceId => Err(CodegenError::not_supported(
            "`TraceId` - `replay` expressions are not compiled to native code yet; use the interpreter (`corvid run --target interpreter`)",
            span,
        )),
        // std:db in a built program — the runtime's reference-counted
        // handle object.
        Type::DbHandle => Ok(I64),
        Type::JsonValue => Err(CodegenError::not_supported(
            "`JsonValue` - the executing JSON surface (`json_parse` / `json_get_*` from std/json.cor) runs on the interpreter only: a JSON value is not compiled to native code yet. Use the interpreter (`corvid run --target interpreter`).",
            span,
        )),
        Type::JsonBuilder => Err(CodegenError::not_supported(
            "`JsonBuilder` - the JSON builder surface (`json_object_new` / `json_object_set_*` / `json_object_finish` from std/json.cor) runs on the interpreter only: a JSON builder is not compiled to native code yet. Use the interpreter (`corvid run --target interpreter`).",
            span,
        )),
        Type::JsonError => Err(CodegenError::cranelift(
            "internal compiler error: `JsonError` reached native lowering; `compile_to_object` represents it as a record first",
            span,
        )),
        Type::Refused => Err(CodegenError::cranelift(
            "internal compiler error: `Refused` reached native lowering; `compile_to_object` represents it as a record first",
            span,
        )),
        Type::RegexMatch => Err(CodegenError::cranelift(
            "`RegexMatch` reached lowering before `compile_to_object` rewrote it as its record",
            span,
        )),
        Type::TextChunk => Err(CodegenError::cranelift(
            "internal compiler error: a `TextChunk` reached native lowering; `compile_to_object` represents it as a record first",
            span,
        )),
        Type::Failure | Type::FailureKind => Err(CodegenError::cranelift(
            "internal compiler error: a `Failure` reached native lowering; `compile_to_object` represents it as a record first",
            span,
        )),
        // B06, B04 — a native `Decimal`, time, currency, locale or
        // `Bytes` value is a String holding its canonical text.
        Type::Decimal | Type::Duration | Type::Instant | Type::TimeZone | Type::ZonedTime | Type::Currency | Type::Locale | Type::Bytes => Ok(I64),
        // Native dispatch N3 — a pointer to the runtime's secret object.
        Type::Secret => Ok(I64),
        Type::Upload(_) => Err(CodegenError::not_supported(
            "`Upload<Format>` - file uploads are an HTTP-boundary type served by `corvid serve` (multipart), not the native backend; the application contract and its OpenAPI projection describe the surface. Use the interpreter/serve tier until native upload lowering lands.",
            span,
        )),
        Type::Ranked(_) => Err(CodegenError::not_supported(
            "`Ranked<T>` - a search result comes from a table search, and tables run on the interpreter until they compile natively; `corvid run` picks the interpreter for them.",
            span,
        )),
        Type::Conflict(_, _) => Err(CodegenError::not_supported(
            "`Conflict<Row>` - a conflict comes from a table write, and tables run on the interpreter until they compile natively; `corvid run` picks the interpreter for them.",
            span,
        )),
        Type::Response(_) => Err(CodegenError::not_supported(
            "`Response<Body>` - a connector response comes from a connector call, which runs on the interpreter until native dispatch of runtime-owned calls lands; `corvid run` picks the interpreter for it.",
            span,
        )),
        Type::Page(_) => Err(CodegenError::not_supported(
            "`Page<Item>` - cursor pagination is an HTTP-boundary type served by `corvid serve`, not the native backend; the application contract describes the surface. Use the interpreter/serve tier until native pagination lowering lands.",
            span,
        )),
        Type::Unknown => Err(CodegenError::cranelift(
            "encountered `Unknown` type at codegen — typecheck should have caught this",
            span,
        )),
    }
}

pub(super) fn define_agent(
    module: &mut ObjectModule,
    agent: &IrAgent,
    func_id: FuncId,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    runtime: &RuntimeFuncs,
) -> Result<(), CodegenError> {
    // A run-time error in this agent is given a line when its spans are
    // offsets into the root file: not an imported module's agent, and
    // not one the compiler lifted out of another.
    let written = !agent.name.starts_with("__corvid_");
    runtime.line_known.set(written && !runtime.agent_modules.contains_key(&agent.id));
    runtime.current_agent.set(written.then_some(agent.id));
    // Whether a stop in this agent is held is answered for it alone.
    let _within = runtime.outage_plan.within(agent.id);
    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(
        UserFuncName::user(0, func_id.as_u32()),
        module
            .declarations()
            .get_function_decl(func_id)
            .signature
            .clone(),
    );

    let mut builder_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);

        let mut env: HashMap<LocalId, (Variable, clir::Type)> = HashMap::new();
        runtime.next_variable.set(0);
        let mut loop_stack: Vec<LoopCtx> = Vec::new();

        // The agent's trace frame (native agent nesting NN-1): entered here,
        // left by each return of its body. An arm the compiler lifted into
        // an agent is part of its block and has none.
        let framed = !crate::outage_lift::is_lifted_arm(&agent.name);
        if framed {
            let name = super::prompt::emit_string_const(&mut builder, module, runtime, &agent.name, agent.span)?;
            let enter = module.declare_func_in_func(runtime.agent_enter, builder.func);
            builder.ins().call(enter, &[name]);
        }
        // The risk its `@approval` declares, held until it returns.
        let risk = runtime.declared_risks.get(&agent.id).cloned();
        if let Some(risk) = &risk {
            let text = super::prompt::emit_string_const(&mut builder, module, runtime, risk, agent.span)?;
            let enter = module.declare_func_in_func(runtime.declared_risk_enter, builder.func);
            builder.ins().call(enter, &[text]);
            emit_release(&mut builder, module, runtime, text);
        }
        // A row `show_each` draws opens its scope before its calc is
        // called, and each return closes it (`shown_rows`).
        let row_calc = runtime.outage_plan.row_draws.get(&agent.id).cloned();
        if let Some(calc) = &row_calc {
            let position = builder.block_params(entry)[1];
            let of = builder.block_params(entry)[2];
            let calc = super::prompt::emit_string_const(&mut builder, module, runtime, calc, agent.span)?;
            let begin = module.declare_func_in_func(runtime.row_scope_begin, builder.func);
            builder.ins().call(begin, &[position, of, calc]);
            emit_release(&mut builder, module, runtime, calc);
        }
        let outer_row = runtime.in_row_scope.replace(row_calc.is_some());
        let outer_risk = runtime.holds_declared_risk.replace(risk.is_some());
        let outer_body = runtime.in_agent_body.replace(framed);
        let outer_page = runtime.returns_page_status.replace(runtime.page_handlers.contains(&agent.id));
        // A function a calc rule reaches counts a round as its body begins,
        // as the interpreter counts one when it enters a body.
        runtime.rules.counting.set(crate::rule_rounds::Counting::of(agent, &runtime.rules.reached));
        if runtime.rules.counting.get() == crate::rule_rounds::Counting::Declared {
            super::rule_rounds::emit_round(&mut builder, module, runtime);
        }

        for (i, p) in agent.params.iter().enumerate() {
            let block_arg = builder.block_params(entry)[i];
            let ty = cl_type_for(&p.ty, p.span)?;
            let var = runtime.declare_variable(&mut builder, ty);
            if is_refcounted_type(&p.ty) {
                builder.declare_value_needs_stack_map(block_arg);
            }
            builder.def_var(var, block_arg);
            env.insert(p.local_id, (var, ty));
        }
        // An action that takes a `Caller` holds it against its `requires`
        // before anything else runs, as the interpreter checks every call
        // (shared actions).
        if let Some(policy) = runtime.action_policies.get(&agent.id) {
            let callers = runtime.caller_params.get(&agent.id).cloned().unwrap_or_default();
            for (i, p) in agent.params.iter().enumerate() {
                if !callers.contains(&i) {
                    continue;
                }
                let block_arg = builder.block_params(entry)[i];
                let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, &p.ty, p.span)?;
                let plan = module.declare_data_in_func(plan, builder.func);
                let plan = builder.ins().symbol_value(I64, plan);
                let plan_len = builder.ins().iconst(I64, plan_len);
                let table = module.declare_data_in_func(table, builder.func);
                let table = builder.ins().symbol_value(I64, table);
                let policy_text = super::prompt::emit_string_const(&mut builder, module, runtime, policy, p.span)?;
                let check = module.declare_func_in_func(runtime.action_check_caller, builder.func);
                builder.ins().call(check, &[block_arg, plan, plan_len, table, policy_text]);
                emit_release(&mut builder, module, runtime, policy_text);
            }
        }
        // A refined parameter is checked when the call starts, as on the
        // interpreter (parameter refinements PR-2). In a library the body's
        // first statement tests the slot, so the failure may be held (LF-3c).
        // A stop is placed at the agent, where the interpreter places it.
        let holds = runtime.outage_plan.checks_parameters_on_entry(agent);
        for (i, p) in agent.params.iter().enumerate() {
            let block_arg = builder.block_params(entry)[i];
            super::expr::hold_parameter_refinement(&mut builder, module, runtime, &agent.name, p, block_arg, holds, agent.span)?;
        }

        // A refcounted local first bound inside a loop but needed after
        // an iteration is bound here, with no value, as a parameter is, so
        // its `Let` in the loop is a rebinding that releases the previous
        // iteration's value. The ownership analysis reads the same set
        // (`dataflow::loop_carried_locals`).
        for (local_id, ty) in crate::dataflow::loop_carried_locals(agent) {
            if env.contains_key(&local_id) {
                continue;
            }
            let cl_ty = cl_type_for(&ty, agent.span)?;
            let var = runtime.declare_variable(&mut builder, cl_ty);
            let nothing = builder.ins().iconst(cl_ty, 0);
            builder.def_var(var, nothing);
            env.insert(local_id, (var, cl_ty));
        }

        let lowered = lower_block(
            &mut builder,
            &agent.body,
            &agent.return_ty,
            &mut env,
            &mut loop_stack,
            func_ids_by_def,
            module,
            runtime,
        )?;

        match lowered {
            BlockOutcome::Normal => {
                if builder.current_block().is_some() {
                    let cur = builder.current_block().unwrap();
                    let last_inst = builder.func.layout.last_inst(cur);
                    let terminated = last_inst
                        .map(|i| builder.func.dfg.insts[i].opcode().is_terminator())
                        .unwrap_or(false);
                    if !terminated {
                        // A streaming agent's body ends by running off its
                        // end: its stream has no more items (NS-6b).
                        if crate::streaming_agent::agent_yields(agent) {
                            let none = builder.ins().iconst(I64, 0);
                            super::stmt::emit_function_return(&mut builder, none, module, runtime);
                        } else if matches!(agent.return_ty, Type::Nothing) {
                            // A `-> Nothing` body that ends without a
                            // `return` has returned, as on the interpreter.
                            super::stmt::emit_function_return_void(&mut builder, module, runtime);
                        } else {
                            builder
                                .ins()
                                .trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
                        }
                    }
                }
            }
            BlockOutcome::Terminated => {}
        }
        runtime.in_agent_body.set(outer_body);
        runtime.holds_declared_risk.set(outer_risk);
        runtime.in_row_scope.set(outer_row);
        runtime.returns_page_status.set(outer_page);

        builder.finalize();
    }

    define_function_with_stack_maps(
        module,
        func_id,
        &mut ctx,
        runtime,
        agent.span,
        &format!("agent `{}`", agent.name),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_types::types::ImportedStructType;

    /// Slice G0-2: a `pub extern "c"`-free agent that mentions an
    /// imported struct in its signature must lower to the same handle
    /// width as a file-local struct, not be rejected. Cross-file field
    /// layout now lives in the merged `ir.types` table (corvid-ir slice
    /// G0-1), so there is no longer a reason to reject the type here.
    #[test]
    fn cl_type_for_treats_imported_struct_like_local_struct() {
        let span = corvid_ast::Span::new(0, 0);
        let local = cl_type_for(&Type::Struct(DefId(3)), span)
            .expect("local struct lowers to a handle");
        let imported = cl_type_for(
            &Type::ImportedStruct(ImportedStructType {
                module_path: "std/auth.cor".to_string(),
                def_id: DefId(42),
                name: "Actor".to_string(),
            }),
            span,
        )
        .expect("imported struct lowers to a handle (G0-2)");
        assert_eq!(
            imported, local,
            "imported struct must lower identically to a local struct"
        );
        assert_eq!(imported, I64);
    }
}
