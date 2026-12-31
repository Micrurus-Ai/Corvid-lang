use super::*;

pub(super) fn ir_uses_runtime(ir: &IrFile) -> bool {
    ir.agents.iter().any(|a| block_uses_runtime(&a.body))
}

fn block_uses_runtime(block: &IrBlock) -> bool {
    block.stmts.iter().any(stmt_uses_runtime)
}

fn stmt_uses_runtime(stmt: &IrStmt) -> bool {
    match stmt {
        IrStmt::Let { value, .. } => expr_uses_runtime(value),
        IrStmt::Assign { path, value, .. } => {
            path.iter().any(|seg| match seg {
                corvid_ir::IrPathSeg::Index(idx) => expr_uses_runtime(idx),
                corvid_ir::IrPathSeg::Field(_) => false,
            }) || expr_uses_runtime(value)
        }
        // A streaming agent's body runs on the runtime's coroutine, which
        // waits on its handle (native streamed prompts NS-6b).
        IrStmt::Yield { .. } => true,
        IrStmt::Return { value: Some(e), .. } => expr_uses_runtime(e),
        IrStmt::Return { value: None, .. } => false,
        IrStmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            expr_uses_runtime(cond)
                || block_uses_runtime(then_block)
                || else_block.as_ref().map(block_uses_runtime).unwrap_or(false)
        }
        IrStmt::For { iter, body, .. } => expr_uses_runtime(iter) || block_uses_runtime(body),
        IrStmt::While { cond, body, .. } => expr_uses_runtime(cond) || block_uses_runtime(body),
        IrStmt::Destructure { value, .. } => expr_uses_runtime(value),
        IrStmt::Parallel { .. } => true,
        // An `atomic:` block is treated as a barrier, holding everything.
        IrStmt::Atomic { .. } => true,
        IrStmt::Approve { .. } => true,
        IrStmt::Expr { expr, .. } => expr_uses_runtime(expr),
        IrStmt::Break { .. } | IrStmt::Continue { .. } | IrStmt::Pass { .. } => false,
        // Dup/Drop emit direct runtime calls (corvid_retain/release)
        // but those don't need the async bridge — runtime is a C ABI
        // library linked in regardless.
        IrStmt::Dup { .. } | IrStmt::Drop { .. } => false,
    }
}

fn expr_uses_runtime(expr: &IrExpr) -> bool {
    match &expr.kind {
        IrExprKind::MapLiteral { keys, values } => {
            keys.iter().chain(values).any(expr_uses_runtime)
        }
        IrExprKind::Match { scrutinee, arms } => {
            expr_uses_runtime(scrutinee)
                || arms.iter().any(|arm| {
                    arm.guard.as_ref().is_some_and(expr_uses_runtime)
                        || expr_uses_runtime(&arm.body)
                })
        }
        // The runtime runs a fan-out's items.
        IrExprKind::ParallelFor { .. } => true,
        IrExprKind::Lambda { body, .. } => expr_uses_runtime(body),
        IrExprKind::StructLiteral { fields, spread, .. } => {
            fields.iter().any(|(_, v)| expr_uses_runtime(v))
                || spread.as_ref().is_some_and(|s| expr_uses_runtime(s))
        }
        IrExprKind::PageNew { items, next_cursor } => {
            expr_uses_runtime(items) || expr_uses_runtime(next_cursor)
        }
        IrExprKind::TableOp { .. } | IrExprKind::TableQuery { .. } => true,
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            expr_uses_runtime(receiver) || args.iter().any(expr_uses_runtime)
        }
        IrExprKind::Literal(_) | IrExprKind::Local { .. } | IrExprKind::Decl { .. } => false,
        IrExprKind::Call { kind, args, .. } => {
            // A model call runs in the runtime, which opens the program's
            // models when it is built (native local models NL-2b).
            let self_needs = matches!(kind, IrCallKind::Tool { .. } | IrCallKind::Prompt { .. } | IrCallKind::Model { .. } | IrCallKind::Tokenizer { .. } | IrCallKind::Embed { .. } | IrCallKind::Speak { .. } | IrCallKind::Draw { .. });
            self_needs || args.iter().any(expr_uses_runtime)
        }
        IrExprKind::FieldAccess { target, .. } => expr_uses_runtime(target),
        IrExprKind::UnwrapGrounded { value } => expr_uses_runtime(value),
        IrExprKind::Index { target, index } => {
            expr_uses_runtime(target) || expr_uses_runtime(index)
        }
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            expr_uses_runtime(left) || expr_uses_runtime(right)
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
            expr_uses_runtime(operand)
        }
        IrExprKind::List { items } => items.iter().any(expr_uses_runtime),
        // Result/Option IR variants recurse into sub-expressions. The
        // wrappers themselves don't use the async runtime, but a
        // `?`-propagated tool call inside `inner` still does.
        IrExprKind::WeakNew { strong: inner }
        | IrExprKind::WeakUpgrade { weak: inner }
        | IrExprKind::StreamSplitBy { stream: inner, .. }
        | IrExprKind::StreamMerge { groups: inner, .. }
        | IrExprKind::StreamOrderedBy { stream: inner, .. }
        | IrExprKind::StreamResumeToken { stream: inner }
        | IrExprKind::ResumeStream { token: inner, .. }
        | IrExprKind::ResultOk { inner }
        | IrExprKind::ResultErr { inner }
        | IrExprKind::OptionSome { inner }
        | IrExprKind::Ask { prompt: inner, .. }
        | IrExprKind::Choose { options: inner }
        | IrExprKind::TryPropagate { inner } => expr_uses_runtime(inner),
        IrExprKind::OptionNone | IrExprKind::Outage(corvid_ir::IrOutage::Pending | corvid_ir::IrOutage::Clear { .. } | corvid_ir::IrOutage::Unwind | corvid_ir::IrOutage::DeadlineBegin(_) | corvid_ir::IrOutage::DeadlineEnd | corvid_ir::IrOutage::DeadlineDepth | corvid_ir::IrOutage::Failure) => false,
        IrExprKind::TrustBoundary { inner: body, .. } | IrExprKind::Outage(corvid_ir::IrOutage::Checked(body) | corvid_ir::IrOutage::PendingFor(body)) | IrExprKind::TryRetry { body, .. } => {
            expr_uses_runtime(body)
        }
        IrExprKind::Replay {
            trace,
            arms,
            else_body,
        } => {
            // Replay dispatch itself reads a trace via the runtime,
            // so ANY replay expression needs the async bridge even
            // if every arm body is pure. Short-circuit to true.
            let _ = (trace, arms, else_body);
            true
        }
    }
}

/// Emit a signature-aware `int main(int argc, char** argv)` that:
///
///   1. Calls `corvid_init()` to register the leak-counter atexit.
///   2. Checks the number of arguments and reads each `argv[i+1]` as
///      the interpreter reads it, through the runtime's
///      `corvid_entry_argument_count` and `corvid_entry_argument`, which
///      refuse in the interpreter's words.
///   4. Calls the entry agent.
///   5. Prints the result via the matching helper.
///   6. Returns 0.
///
/// Replaces the original `corvid_entry` trampoline. Now that the
/// codegen knows the entry signature at emit time, generating `main`
/// directly avoids the C-shim-with-introspection trap.
pub(super) fn emit_entry_main(
    module: &mut ObjectModule,
    entry_agent: &IrAgent,
    entry_func_id: FuncId,
    runtime: &RuntimeFuncs,
    // Emit `corvid_runtime_init()` + `atexit(corvid_runtime_shutdown)`
    // only if the program actually needs the async runtime. Passing `false`
    // keeps compiled binaries as small + fast-starting as they were in
    // startup benchmark baseline.
    uses_runtime: bool,
    connector_specs: Option<&str>,
    // The tables the program checks before it reads its arguments, as
    // `corvid run` checks them before it runs (`corvid_entry_check_tables`).
    start_tables: Option<&str>,
) -> Result<(), CodegenError> {
    // I32 is imported at file scope since runtime setup needs it in
    // `declare_runtime_funcs` too.

    // Validate that every entry parameter and the return type are
    // representable at the command-line / stdout boundary. Struct and
    // List are deliberately excluded — they need a serialization implementation.
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    check_entry_boundary(entry_agent, &types)?;

    // main signature: (i32 argc, i64 argv) -> i32
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(I32));
    sig.params.push(AbiParam::new(I64));
    sig.returns.push(AbiParam::new(I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &sig)
        .map_err(|e| CodegenError::cranelift(format!("declare main: {e}"), entry_agent.span))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(
        UserFuncName::user(0, main_id.as_u32()),
        module
            .declarations()
            .get_function_decl(main_id)
            .signature
            .clone(),
    );

    let mut bctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut bctx);
        let entry_block = builder.create_block();
        builder.append_block_params_for_function_params(entry_block);
        builder.switch_to_block(entry_block);
        builder.seal_block(entry_block);

        let argc_i32 = builder.block_params(entry_block)[0];
        let argv = builder.block_params(entry_block)[1];

        // 1. corvid_init() — registers atexit handler for leak counters.
        let init_ref = module.declare_func_in_func(runtime.entry_init, builder.func);
        builder.ins().call(init_ref, &[]);

        // If the program uses the async runtime, build
        // the tokio + corvid runtime globals NOW, eagerly. Shutdown is
        // registered via `atexit` so worker threads join cleanly at
        // exit. Shutdown runs BEFORE the leak-counter atexit (atexit
        // is LIFO), so any refcount activity from the runtime settles
        // before the counter prints — that's the intended ordering.
        emit_runtime_start(&mut builder, module, runtime, uses_runtime, connector_specs, entry_agent.span)?;
        super::build_mark::emit_server_checks(&mut builder, module, runtime);
        if let Some(tables) = start_tables {
            let tables = super::prompt::emit_string_const(&mut builder, module, runtime, tables, entry_agent.span)?;
            let check = module.declare_func_in_func(runtime.entry_check_tables, builder.func);
            builder.ins().call(check, &[tables]);
        }

        // 2. The arguments, read as the interpreter reads them: the count
        // checked once, then each argument by the request-text rule and
        // decoded into its parameter's native value, refused in the
        // interpreter's words (`corvid_runtime::command_line_arguments`).
        let table = super::prompt::emit_string_const(&mut builder, module, runtime, &argument_table(entry_agent, runtime)?, entry_agent.span)?;
        let argc_i64 = builder.ins().sextend(I64, argc_i32);
        let given = builder.ins().iadd_imm(argc_i64, -1);
        let count_ref = module.declare_func_in_func(runtime.entry_argument_count, builder.func);
        builder.ins().call(count_ref, &[table, given]);

        // 3. Decode each parameter from argv[i+1].
        let mut decoded_args: Vec<ClValue> = Vec::with_capacity(entry_agent.params.len());
        for (i, p) in entry_agent.params.iter().enumerate() {
            // Load argv[i+1] (a C string pointer).
            let cstr = builder.ins().load(
                I64,
                cranelift_codegen::ir::MemFlags::trusted(),
                argv,
                ((i as i32) + 1) * 8,
            );
            let index = builder.ins().iconst(I64, i as i64);
            let words = super::route_main::plan_words(&mut builder, module, runtime, &p.ty, p.span)?;
            let read = module.declare_func_in_func(runtime.entry_argument, builder.func);
            let call = builder.ins().call(read, &[table, index, cstr, words[0], words[1], words[2]]);
            let bits = builder.inst_results(call)[0];
            decoded_args.push(match cl_type_for(&p.ty, p.span)? {
                I8 => builder.ins().ireduce(I8, bits),
                F64 => builder.ins().bitcast(F64, cranelift_codegen::ir::MemFlags::new(), bits),
                _ => bits,
            });
        }

        let entry_ref = module.declare_func_in_func(entry_func_id, builder.func);
        let bench_enabled_ref =
            module.declare_func_in_func(runtime.bench_server_enabled, builder.func);
        let bench_next_ref = module.declare_func_in_func(runtime.bench_next_trial, builder.func);
        let bench_finish_ref =
            module.declare_func_in_func(runtime.bench_finish_trial, builder.func);

        let bench_mode = builder.ins().call(bench_enabled_ref, &[]);
        let bench_enabled = builder.inst_results(bench_mode)[0];
        let bench_check_b = builder.create_block();
        let bench_body_b = builder.create_block();
        builder.append_block_param(bench_body_b, I64);
        let bench_done_b = builder.create_block();
        let normal_call_b = builder.create_block();
        let bench_cmp = builder.ins().icmp_imm(IntCC::NotEqual, bench_enabled, 0);
        builder
            .ins()
            .brif(bench_cmp, bench_check_b, &[], normal_call_b, &[]);

        builder.switch_to_block(bench_check_b);
        let next_trial_call = builder.ins().call(bench_next_ref, &[]);
        let trial_idx = builder.inst_results(next_trial_call)[0];
        let has_trial = builder.ins().icmp_imm(IntCC::NotEqual, trial_idx, 0);
        builder
            .ins()
            .brif(has_trial, bench_body_b, &[trial_idx], bench_done_b, &[]);

        builder.switch_to_block(bench_body_b);
        let trial_idx = builder.block_params(bench_body_b)[0];
        if let Some(bound) = entry_agent.cost_budget {
            emit_budget_scope_begin(&mut builder, module, runtime, bound, entry_agent.span)?;
        }
        let entry_call = builder.ins().call(entry_ref, &decoded_args);
        if entry_agent.cost_budget.is_some() {
            emit_budget_scope_end(&mut builder, module, runtime);
        }
        // An outage nothing caught stops here, before any result is shown.
        if runtime.outage_plan.catches {
            let stop = module.declare_func_in_func(runtime.outage_stop_if_pending, builder.func);
            builder.ins().call(stop, &[]);
        }
        builder.ins().call(bench_finish_ref, &[trial_idx]);
        if let Some(result_val) = builder.inst_results(entry_call).first().copied() {
            let (return_ty, result_val) = shown_result(&mut builder, module, runtime, &entry_agent.return_ty, result_val);
            emit_entry_result_print(
                &mut builder,
                module,
                runtime,
                return_ty,
                result_val,
                entry_agent.span,
            )?;
        }
        builder.ins().jump(bench_check_b, &[]);
        builder.seal_block(bench_body_b);
        builder.seal_block(bench_check_b);

        builder.switch_to_block(normal_call_b);
        builder.seal_block(normal_call_b);
        let result = emit_traced_agent_call(&mut builder, module, runtime, entry_agent, entry_func_id, &decoded_args, uses_runtime)?;
        if let Some(result_val) = result {
            let (return_ty, result_val) = shown_result(&mut builder, module, runtime, &entry_agent.return_ty, result_val);
            if uses_runtime {
                emit_trace_run_completed(&mut builder, module, runtime, return_ty, result_val, entry_agent.span)?;
            }
            emit_entry_result_print(
                &mut builder,
                module,
                runtime,
                return_ty,
                result_val,
                entry_agent.span,
            )?;
        }
        let zero = builder.ins().iconst(I32, 0);
        builder.ins().return_(&[zero]);

        builder.switch_to_block(bench_done_b);
        builder.seal_block(bench_done_b);
        let zero = builder.ins().iconst(I32, 0);
        builder.ins().return_(&[zero]);
        builder.finalize();
    }

    define_function_with_stack_maps(module, main_id, &mut ctx, runtime, entry_agent.span, "main")?;
    Ok(())
}

/// Call `agent` with `args` as a run: its start recorded in the trace when
/// the program uses the runtime, its `@budget` scope, an outage nothing
/// caught stopped, and the arguments released when ownership is not
/// tracked by the dup/drop pass. Returns the agent's result, if any. The
/// entry agent's `main` and a job runner's call their agent through this.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_traced_agent_call(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    agent: &IrAgent,
    agent_func_id: FuncId,
    decoded_args: &[ClValue],
    uses_runtime: bool,
) -> Result<Option<ClValue>, CodegenError> {
    Ok(emit_traced_agent_call_results(builder, module, runtime, agent, agent_func_id, decoded_args, uses_runtime)?.first().copied())
}

/// [`emit_traced_agent_call`], giving every value the call returns: a page
/// handler returns its page and the refusal it was returned with.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_traced_agent_call_results(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    agent: &IrAgent,
    agent_func_id: FuncId,
    decoded_args: &[ClValue],
    uses_runtime: bool,
) -> Result<Vec<ClValue>, CodegenError> {
    let agent_ref = module.declare_func_in_func(agent_func_id, builder.func);
    if uses_runtime {
        let entry_name_val = emit_string_const(
            builder,
            module,
            runtime,
            &agent.name,
            agent.span,
        )?;
        let entry_arg_tys = agent
            .params
            .iter()
            .map(|param| param.ty.clone())
            .collect::<Vec<_>>();
        let trace_payload = recorded_values_payload(
            builder,
            module,
            runtime,
            &decoded_args,
            &entry_arg_tys,
            agent.span,
        )?;
        let trace_run_started_ref =
            module.declare_func_in_func(runtime.trace_run_started, builder.func);
        builder.ins().call(
            trace_run_started_ref,
            &[
                entry_name_val,
                trace_payload.type_tags,
                trace_payload.count,
                trace_payload.values_ptr,
            ],
        );
        emit_release(builder, module, runtime, trace_payload.type_tags);
        for text in trace_payload.owned_values {
            emit_release(builder, module, runtime, text);
        }
        emit_release(builder, module, runtime, entry_name_val);
    }
    // A handler whose body `yield`s makes its stream by running, as its
    // reader asks for items: its call opens the stream, as any call to a
    // streaming agent does, and its entry holds its `@budget`.
    if let Some(&entry) = runtime.streaming_entries.get(&agent.id) {
        let Type::Stream(item_ty) = &agent.return_ty else {
            return Err(CodegenError::cranelift(format!("streaming agent `{}` is not typed a stream", agent.name), agent.span));
        };
        return Ok(vec![super::streaming::lower_streaming_call(builder, module, runtime, entry, decoded_args, item_ty)]);
    }
    if let Some(bound) = agent.cost_budget {
        emit_budget_scope_begin(builder, module, runtime, bound, agent.span)?;
    }
    let entry_call = builder.ins().call(agent_ref, &decoded_args);
    if agent.cost_budget.is_some() {
        emit_budget_scope_end(builder, module, runtime);
    }
    // An outage nothing caught stops here, before any result is shown.
    if runtime.outage_plan.catches {
        let stop = module.declare_func_in_func(runtime.outage_stop_if_pending, builder.func);
        builder.ins().call(stop, &[]);
    }
    Ok(builder.inst_results(entry_call).to_vec())
}

/// Record the run's result in the trace, as its public JSON text: what the
/// interpreter records for the same run.
pub(super) fn emit_trace_run_completed(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    shown_ty: &Type,
    result_val: ClValue,
    span: Span,
) -> Result<(), CodegenError> {
    // The result as its public JSON text, what the
    // interpreter records for the same run.
    let shown = match shown_ty {
        Type::Grounded(inner) => inner.as_ref(),
        other => other,
    };
    let text = super::public_json::lower_recorded_encode(builder, module, runtime, shown, result_val, span)?;
    let trace_run_completed_ref = module.declare_func_in_func(runtime.trace_run_completed, builder.func);
    builder.ins().call(trace_run_completed_ref, &[text]);
    emit_release(builder, module, runtime, text);
    Ok(())
}

/// Install the program's Python calls, to be installed and checked when the
/// runtime is built: in a program's `main`, and in a library's
/// `corvid_library_declare` before its first call starts its runtime.
/// Nothing for a program that imports no Python.
pub(super) fn emit_register_python_calls(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) -> Result<(), CodegenError> {
    emit_python_calls_checked(builder, module, runtime, i64::from(runtime.python_checked_at_start), span)
}

/// The start check of a program that never starts its runtime: made as the
/// calls are installed, and a missing module is a warning, not a refusal
/// (`corvid_register_python_calls`).
const PYTHON_CHECK_WARNS: i64 = 2;

fn emit_python_calls_checked(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    check_at_start: i64,
    span: Span,
) -> Result<(), CodegenError> {
    if let Some(calls) = &runtime.python_calls {
        let text = super::prompt::emit_string_const(builder, module, runtime, calls, span)?;
        let program = super::prompt::emit_string_const(builder, module, runtime, &runtime.shown_program, span)?;
        let checked = builder.ins().iconst(I64, check_at_start);
        let register_ref = module.declare_func_in_func(runtime.register_python_calls, builder.func);
        builder.ins().call(register_ref, &[text, program, checked]);
    }
    Ok(())
}

/// Start what the program needs before its first call: the connectors'
/// dispatch specs and, when it uses the async runtime, the declarations
/// the runtime is built with, the runtime itself, outage catching, budget
/// stops and the shutdown at exit. Every compiled `main` runs this: the
/// entry agent's and a job runner's.
pub(super) fn emit_runtime_start(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    uses_runtime: bool,
    connector_specs: Option<&str>,
    span: Span,
) -> Result<(), CodegenError> {
    if let Some(specs) = connector_specs {
        let text = super::prompt::emit_string_const(builder, module, runtime, specs, span)?;
        let register_ref = module.declare_func_in_func(runtime.register_connectors, builder.func);
        builder.ins().call(register_ref, &[text]);
    }
    // The runtime checks the program's Python as it starts. A program that
    // starts none calls no Python either, so its check is asked for here.
    if uses_runtime || !runtime.python_checked_at_start {
        emit_register_python_calls(builder, module, runtime, span)?;
    } else {
        emit_python_calls_checked(builder, module, runtime, PYTHON_CHECK_WARNS, span)?;
    }
    // What the build was made for, before the runtime is built.
    super::build_mark::emit_build_mark(builder, module, runtime);
    // The settings it was built with, before the runtime reads them.
    super::build_mark::emit_settings_mark(builder, module, runtime, span)?;
    // The program's rules, which its decoder runs on what it decodes.
    super::rule_entries::emit_register_rules(builder, module, runtime);
    if uses_runtime {
        // The tables the program reaches, before the runtime is built.
        if let Some(tables) = &runtime.tables.declaration {
            let text = super::prompt::emit_string_const(builder, module, runtime, tables, span)?;
            let register_ref = module.declare_func_in_func(runtime.register_tables, builder.func);
            builder.ins().call(register_ref, &[text]);
        }
        if let Some(declarations) = &runtime.model_declarations {
            let text = super::prompt::emit_string_const(builder, module, runtime, declarations, span)?;
            let register_ref = module.declare_func_in_func(runtime.register_models, builder.func);
            builder.ins().call(register_ref, &[text]);
        }
        // The run is recorded where the program's `traces:` says (L5).
        if let Some(declaration) = &runtime.traces_declaration {
            let text = super::prompt::emit_string_const(builder, module, runtime, declaration, span)?;
            let register_ref = module.declare_func_in_func(runtime.register_traces, builder.func);
            builder.ins().call(register_ref, &[text]);
        }
        // The models the program imports, opened beside the binary when
        // the runtime is built (native local models NL-2b).
        if let Some(imports) = &runtime.local_models_declaration {
            let text = super::prompt::emit_string_const(builder, module, runtime, imports, span)?;
            let register_ref = module.declare_func_in_func(runtime.register_local_models, builder.func);
            builder.ins().call(register_ref, &[text]);
        }
        let rt_init_ref = module.declare_func_in_func(runtime.runtime_init, builder.func);
        builder.ins().call(rt_init_ref, &[]);
        if runtime.outage_plan.catches {
            let catching = module.declare_func_in_func(runtime.outage_catching, builder.func);
            builder.ins().call(catching, &[]);
        }
        // A native binary stops when a spend passes a `@budget`, as the
        // interpreter's run does; a library's host decides instead.
        let stops = module.declare_func_in_func(runtime.budget_stops, builder.func);
        builder.ins().call(stops, &[]);

        // Register corvid_runtime_shutdown via libc atexit. atexit
        // itself isn't in RuntimeFuncs because nothing else needs
        // it; declare it inline. Signature: int atexit(void (*)(void)).
        let mut atexit_sig = module.make_signature();
        atexit_sig.params.push(AbiParam::new(I64));
        atexit_sig.returns.push(AbiParam::new(I32));
        let atexit_id = module
            .declare_function("atexit", Linkage::Import, &atexit_sig)
            .map_err(|e| {
                CodegenError::cranelift(format!("declare atexit: {e}"), span)
            })?;
        let atexit_ref = module.declare_func_in_func(atexit_id, builder.func);
        let shutdown_ref = module.declare_func_in_func(runtime.runtime_shutdown, builder.func);
        let shutdown_addr = builder.ins().func_addr(I64, shutdown_ref);
        builder.ins().call(atexit_ref, &[shutdown_addr]);
    }
    Ok(())
}

/// Why the entry agent cannot cross the native command-line boundary, or
/// `Ok` when every parameter and its return can. The one rule: the
/// emitted `main` enforces it, and `corvid run` asks it first so a
/// program it refuses runs on the interpreter instead.
///
/// Arguments arrive as `Int`, `Float`, `Bool` or `String` text. A result
/// prints as both tiers print it (`printed_result` on the interpreter): a
/// scalar as its text, and a record, variant, list, option, result or map
/// as its public JSON form, which native code writes through the embedded
/// plan whenever the type has a native form.
/// The entry agent and each parameter's text shape, which the runtime's
/// argument reader is given: the shape says how the parameter is written
/// as one piece of text, by the rule the interpreter reads it by.
fn argument_table(entry_agent: &IrAgent, runtime: &RuntimeFuncs) -> Result<String, CodegenError> {
    let types_by_id: HashMap<DefId, &corvid_ir::IrType> = runtime.ir_types.iter().map(|(id, ty)| (*id, ty)).collect();
    let plain = |ty: &Type| corvid_ir::has_plain_variants(ty, &types_by_id);
    let params = entry_agent
        .params
        .iter()
        .map(|param| {
            // Taint is compile-time only: the argument is its inner type's text.
            let read_as = match &param.ty {
                Type::Tainted(inner) | Type::Uncertain(inner) => inner.as_ref(),
                other => other,
            };
            corvid_types::text_parameters::text_shape(read_as, &plain)
                .map(|shape| serde_json::json!({"name": param.name, "shape": shape}))
                .ok_or_else(|| CodegenError::cranelift(format!("entry parameter `{}` reached lowering with no text form despite the boundary check", param.name), param.span))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::json!({"agent": entry_agent.name, "params": params}).to_string())
}

pub(crate) fn check_entry_boundary(entry_agent: &IrAgent, types: &[corvid_ir::IrType]) -> Result<(), CodegenError> {
    for p in &entry_agent.params {
        check_entry_boundary_type(&p.ty, p.span, "parameter", types)?;
    }
    check_entry_boundary_type(&entry_agent.return_ty, entry_agent.span, "return", types)
}

/// Whether a result prints as its public JSON form.
fn prints_as_json(ty: &Type) -> bool {
    matches!(ty, Type::Struct(_) | Type::List(_) | Type::Option(_) | Type::Result(_, _) | Type::Map(_, _) | Type::Conflict(_, _))
}

fn check_entry_boundary_type(ty: &Type, span: Span, role: &str, types: &[corvid_ir::IrType]) -> Result<(), CodegenError> {
    // An argument is read as the interpreter reads it: every type written
    // as one piece of request text (`text_shape`) that native code decodes.
    if role == "parameter" {
        let types_by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
        let plain = |ty: &Type| corvid_ir::has_plain_variants(ty, &types_by_id);
        if corvid_types::text_parameters::text_shape(ty, &plain).is_some() {
            return if native_json_encodable_type(ty, types) {
                Ok(())
            } else {
                Err(CodegenError::not_supported(
                    format!("entry agent parameter of type `{}` - native code has no decoder for it yet; take a `String` and convert it inside the program", corvid_ir::type_name_among(types, ty)),
                    span,
                ))
            };
        }
    }
    match ty {
        // Native local models NL-1 — a returned tensor prints the
        // interpreter's form; neither tier reads one from the command line.
        Type::Tensor { .. } | Type::Embedding(_) if role == "return" => Ok(()),
        Type::Tensor { .. } | Type::Embedding(_) => Err(CodegenError::not_supported(
            format!("entry agent {role} of type `{}` - a tensor cannot be read from the command line; build one inside the program with `Tensor.float32(values, shape)` or the other constructors", corvid_ir::type_name_among(types, &ty)),
            span,
        )),
        Type::Segment | Type::ModelOutputs(_) => Err(CodegenError::not_supported(crate::map_support::NATIVE_TENSOR_REQUIREMENTS, span)),
        _ if role == "return" && prints_as_json(ty) => {
            if super::public_json::native_printed_result_type(ty, types) {
                Ok(())
            } else {
                Err(CodegenError::not_supported(
                    format!(
                        "entry agent return of type `{}` - a type in it has no native JSON form, so native code cannot print it",
                        corvid_ir::type_name_among(types, &ty)
                    ),
                    span,
                ))
            }
        }
        Type::Map(_, _) => Err(CodegenError::not_supported(
            format!("entry agent {role} of type `Map<K, V>` - runs on the interpreter only"),
            Span::new(0, 0),
        )),
        Type::Int | Type::Bool | Type::Float | Type::String => Ok(()),
        // Taint is compile-time only: the entry boundary sees the inner.
        Type::Tainted(inner) | Type::Uncertain(inner) => check_entry_boundary_type(inner, span, role, types),
        Type::Struct(_) if role == "parameter" => Err(CodegenError::not_supported(
            "entry agent parameter of a record type - `corvid run` passes each argument as one piece of text; take a `String` and decode it with the record type's `from_json(text)`",
            span,
        )),
        Type::Struct(_) => Ok(()),
        // A record from an imported file is the record it is in the merged
        // program (`imported_record`), so it crosses the boundary as one.
        Type::ImportedStruct(imported) => check_entry_boundary_type(&Type::Struct(imported.def_id), span, role, types),
        Type::List(_) | Type::Nothing | Type::Result(_, _) | Type::Option(_) | Type::Weak(_, _)
        | Type::Stream(_) | Type::Partial(_) | Type::ResumeToken(_) | Type::RouteParams(_) => {
            Err(CodegenError::not_supported(
                format!(
                    "entry agent {role} of type `{}` - the native command line takes arguments written as one piece of text and prints scalars, records, variants, lists, options, results and maps; a `Weak`, `Stream`, `Partial`, `ResumeToken` or `RouteParams` has no form there, nor does a `List`, `Option` or `Result` argument",
                    corvid_ir::type_name_among(types, &ty)
                ),
                span,
            ))
        }
        Type::Grounded(_) if role == "parameter" => Err(CodegenError::not_supported(
            "native command-line arguments carry no source information for a grounded parameter; call this helper from Corvid with a retrieval-backed value",
            span,
        )),
        Type::Grounded(inner) => check_entry_boundary_type(inner, span, role, types),
        Type::TraceId => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `TraceId` - `replay` expressions are not compiled to native code yet; use the interpreter (`corvid run --target interpreter`)"
            ),
            span,
        )),
        Type::DbHandle => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `DbHandle` - a database handle runs on the interpreter only; an entry agent that returns a DB handle has no native command-line representation. Wrap the handle in an agent that returns a printable result (e.g. a query result) for native execution, or use the interpreter tier (`corvid run --target interpreter`)."
            ),
            span,
        )),
        // A `JsonValue` or `JsonBuilder` result prints in the interpreter's
        // words (`corvid_runtime::json::shown_value`, `shown_builder`).
        Type::JsonValue | Type::JsonBuilder if role == "return" => Ok(()),
        Type::JsonValue | Type::JsonBuilder | Type::JsonError => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `{}` - a JSON handle runs on the interpreter only; an entry agent that returns a JSON handle has no native command-line representation. Convert to a printable shape (e.g. via `json_object_finish` returning String) for native execution, or use the interpreter tier (`corvid run --target interpreter`).",
                corvid_ir::type_name_among(types, &ty)
            ),
            span,
        )),
        Type::RegexMatch => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `RegexMatch` - a match has no native command-line representation; return its `text` or positions instead, or use the interpreter tier (`corvid run --target interpreter`)."
            ),
            span,
        )),
        Type::TextChunk => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `TextChunk` - a chunk has no native command-line representation; return its `text` or `to_json()` instead, or use the interpreter tier (`corvid run --target interpreter`)."
            ),
            span,
        )),
        Type::Failure | Type::FailureKind => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `{}` - a caught failure has no native form yet; return its `message` instead, or use the interpreter tier (`corvid run --target interpreter`).",
                corvid_ir::type_name_among(types, &ty)
            ),
            span,
        )),
        Type::Refused => Err(CodegenError::cranelift(
            "internal compiler error: `Refused` reached native lowering; `compile_to_object` represents it as a record first",
            span,
        )),
        Type::Secret => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `Secret` - the command line prints a result and passes arguments as text, so a secret can neither enter nor leave through it; read one with `secret(name)` inside the program"
            ),
            span,
        )),
        // A returned `Decimal`, time, currency or locale value prints its
        // canonical text, and a returned `Bytes` prints `Bytes(<hex>)`, as
        // the interpreter prints them.
        // Each of these is read from its text above when a parameter, and
        // printed in its canonical text when a result.
        Type::Decimal | Type::Duration | Type::Instant | Type::TimeZone | Type::ZonedTime | Type::Currency | Type::Locale | Type::Bytes => Ok(()),
        Type::Ranked(_) => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `{}` - a search result comes from a table search, which runs on the interpreter until tables compile natively",
                corvid_ir::type_name_among(types, &ty)
            ),
            span,
        )),
        Type::Conflict(_, _) => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `{}` - native code does not read a conflict from the command line yet; build one inside the program with `Changed(row)`, `Deleted` or `Taken(row)`",
                corvid_ir::type_name_among(types, &ty)
            ),
            span,
        )),
        Type::Response(_) => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `{}` - a connector response never crosses the command-line boundary; return its `body()` or `status()`",
                corvid_ir::type_name_among(types, &ty)
            ),
            span,
        )),
        Type::Upload(_) | Type::Page(_) => Err(CodegenError::not_supported(
            format!(
                "entry agent {role} of type `{}` - uploads and pagination are HTTP-boundary types served by `corvid serve`, not the native command-line boundary; the application contract describes the surface. Use the interpreter/serve tier.",
                corvid_ir::type_name_among(types, &ty)
            ),
            span,
        )),
        Type::Function { .. } | Type::Unknown => Err(CodegenError::cranelift(
            format!("entry agent {role} has un-printable type `{}`", corvid_ir::type_name_among(types, &ty)),
            span,
        )),
    }
}

/// The entry agent's result as the command line shows and records it. A
/// grounded number is a heap value in native code (grounded methods
/// GM-4a): its number is read out and the value released, and it is shown
/// as its plain type. Every other result is shown as it is.
pub(super) fn shown_result<'a>(
    builder: &mut FunctionBuilder<'_>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    return_ty: &'a Type,
    result: ClValue,
) -> (&'a Type, ClValue) {
    // A grounded `Option` is a heap value too (GO-1): the option is read
    // out and shown as a plain one.
    if crate::grounded_option(return_ty) {
        let plain = super::expr::ungrounded(return_ty);
        return (plain, super::expr::take_grounded_option(builder, module, runtime, result, plain));
    }
    if !crate::grounded_scalar(return_ty) {
        return (return_ty, result);
    }
    let plain = super::expr::ungrounded(return_ty);
    (plain, super::expr::take_grounded_number(builder, module, runtime, result, plain))
}

fn emit_entry_result_print(
    builder: &mut FunctionBuilder<'_>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    return_ty: &Type,
    result_val: ClValue,
    span: Span,
) -> Result<(), CodegenError> {
    match return_ty {
        Type::Int => {
            let r = module.declare_func_in_func(runtime.print_i64, builder.func);
            builder.ins().call(r, &[result_val]);
        }
        Type::Bool => {
            let widened = builder.ins().uextend(I64, result_val);
            let r = module.declare_func_in_func(runtime.print_bool, builder.func);
            builder.ins().call(r, &[widened]);
        }
        Type::Float => {
            let r = module.declare_func_in_func(runtime.print_f64, builder.func);
            builder.ins().call(r, &[result_val]);
        }
        // B06 — a native `Decimal`, time, currency or locale value is
        // its canonical text.
        Type::String | Type::Decimal | Type::Duration | Type::Instant | Type::TimeZone | Type::ZonedTime | Type::Currency | Type::Locale => {
            builder.declare_value_needs_stack_map(result_val);
            let r = module.declare_func_in_func(runtime.print_string, builder.func);
            builder.ins().call(r, &[result_val]);
            emit_release(builder, module, runtime, result_val);
        }
        // B04 — `Bytes(<hex>)`, the interpreter's printed form, written
        // by the runtime from the same `Debug` form.
        Type::Bytes => {
            let display = runtime.bytes_operations.get(&crate::bytes_methods::BytesOperation::Display).copied().ok_or_else(|| {
                CodegenError::cranelift("the `Bytes` display operation was not declared", span)
            })?;
            let display = module.declare_func_in_func(display, builder.func);
            let call = builder.ins().call(display, &[result_val]);
            let text = builder.inst_results(call)[0];
            builder.declare_value_needs_stack_map(text);
            let r = module.declare_func_in_func(runtime.print_string, builder.func);
            builder.ins().call(r, &[text]);
            emit_release(builder, module, runtime, text);
            emit_release(builder, module, runtime, result_val);
        }
        // Native local models NL-1 — `Tensor<Float32, [1, 2]> [1.5, 2]`,
        // the interpreter's printed form, from the same `Display`.
        Type::Tensor { .. } | Type::Embedding(_) => {
            let display = runtime.tensor_operations.get(&crate::tensor_methods::TensorOperation::Display).copied().ok_or_else(|| {
                CodegenError::cranelift("the `Tensor` display operation was not declared", span)
            })?;
            let display = module.declare_func_in_func(display, builder.func);
            let call = builder.ins().call(display, &[result_val]);
            let text = builder.inst_results(call)[0];
            builder.declare_value_needs_stack_map(text);
            let r = module.declare_func_in_func(runtime.print_string, builder.func);
            builder.ins().call(r, &[text]);
            emit_release(builder, module, runtime, text);
            emit_release(builder, module, runtime, result_val);
        }
        // `JsonValue({"a":1})` and `JsonBuilder(2 fields)`, the
        // interpreter's printed forms, written by the runtime.
        Type::JsonValue | Type::JsonBuilder => {
            let display = if *return_ty == Type::JsonValue { runtime.json_value_display } else { runtime.json_builder_display };
            let display = module.declare_func_in_func(display, builder.func);
            let call = builder.ins().call(display, &[result_val]);
            let text = builder.inst_results(call)[0];
            builder.declare_value_needs_stack_map(text);
            let r = module.declare_func_in_func(runtime.print_string, builder.func);
            builder.ins().call(r, &[text]);
            emit_release(builder, module, runtime, text);
            emit_release(builder, module, runtime, result_val);
        }
        // A record, variant, list, option, result or map prints its
        // public JSON form, through the embedded plan, as the interpreter
        // prints it (`printed_result`).
        ty if prints_as_json(ty) => {
            builder.declare_value_needs_stack_map(result_val);
            let json_str = super::public_json::lower_printed_result_encode(builder, module, runtime, ty, result_val, span)?;
            builder.declare_value_needs_stack_map(json_str);
            let print_ref = module.declare_func_in_func(runtime.print_string, builder.func);
            builder.ins().call(print_ref, &[json_str]);
            emit_release(builder, module, runtime, json_str);
            if is_refcounted_type(ty) {
                emit_release(builder, module, runtime, result_val);
            }
        }
        Type::Grounded(inner) => {
            emit_entry_result_print(builder, module, runtime, inner, result_val, span)?;
        }
        _ => unreachable!("boundary check rejected non-printable returns"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_entry_boundary_type;
    use corvid_ast::Span;
    use corvid_resolve::DefId;
    use corvid_types::types::ImportedStructType;
    use corvid_types::Type;

    #[test]
    fn command_line_can_print_grounded_text_but_cannot_supply_its_provenance() {
        let ty = Type::Grounded(Box::new(Type::String));
        let span = Span::new(0, 0);
        let error = check_entry_boundary_type(&ty, span, "parameter", &[]).unwrap_err();
        assert!(error.to_string().contains("source information"));
        check_entry_boundary_type(&ty, span, "return", &[]).unwrap();
    }

    /// A record from an imported file meets the boundary as the record it
    /// is in the merged program: returned, it prints as JSON; taken as a
    /// parameter, it is told what a record declared here is told.
    #[test]
    fn an_imported_record_crosses_the_entry_boundary_as_a_local_one_does() {
        let imported = Type::ImportedStruct(ImportedStructType {
            def_id: DefId(7),
            name: "Ticket".to_string(),
            module_path: "./types".to_string(),
        });
        let declared_here = Type::Struct(DefId(7));
        let span = Span::new(0, 0);
        let told = |ty: &Type| check_entry_boundary_type(ty, span, "parameter", &[]).unwrap_err().to_string();
        assert_eq!(told(&imported), told(&declared_here));
        assert!(!told(&imported).contains("ImportedStruct"), "{}", told(&imported));
    }
}
