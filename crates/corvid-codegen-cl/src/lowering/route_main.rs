//! A built server's route runner `main` (native route handlers NR-1): one
//! binary, run once per request, that runs the route its server matched.
//!
//! `main` starts the runtime and hands it the route table
//! (`corvid_route_select`), which reads the request from the environment and
//! answers with the route's position. It then decodes the handler's `path`,
//! `query` and `body` arguments through their types' plans
//! (`corvid_route_path`, `corvid_route_query`, `corvid_route_body`),
//! refusing a value not of its type as `corvid serve` does. It calls the handler as the entry `main` calls its agent, and prints
//! its answer (`corvid_route_answered`).

use super::*;
use corvid_ir::IrFile;

/// Emit the route runner's `main` for `routes`, the program's routes in the
/// order the server numbers them.
pub(super) fn emit_route_runner_main(
    module: &mut ObjectModule,
    ir: &IrFile,
    routes: &[crate::route_runner::RunnerRoute],
    facts: &crate::route_runner::RunnerFacts,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    runtime: &RuntimeFuncs,
    connector_specs: Option<&str>,
) -> Result<(), CodegenError> {
    let span = Span::new(0, 0);
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(I32));
    sig.params.push(AbiParam::new(I64));
    sig.returns.push(AbiParam::new(I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &sig)
        .map_err(|e| CodegenError::cranelift(format!("declare main: {e}"), span))?;
    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(
        UserFuncName::user(0, main_id.as_u32()),
        module.declarations().get_function_decl(main_id).signature.clone(),
    );
    let mut bctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut bctx);
        let entry_block = builder.create_block();
        builder.append_block_params_for_function_params(entry_block);
        builder.switch_to_block(entry_block);
        builder.seal_block(entry_block);

        let init_ref = module.declare_func_in_func(runtime.entry_init, builder.func);
        builder.ins().call(init_ref, &[]);
        super::entry::emit_runtime_start(&mut builder, module, runtime, true, connector_specs, span)?;

        let table = crate::route_runner::runner_table_json(routes, facts);
        let table_text = super::prompt::emit_string_const(&mut builder, module, runtime, &table, span)?;
        let select = module.declare_func_in_func(runtime.route_select, builder.func);
        let call = builder.ins().call(select, &[table_text]);
        let selected = builder.inst_results(call)[0];
        emit_release(&mut builder, module, runtime, table_text);

        let mut switch = cranelift_frontend::Switch::new();
        let blocks: Vec<_> = routes.iter().map(|_| builder.create_block()).collect();
        for (index, block) in blocks.iter().enumerate() {
            switch.set_entry(index as u128, *block);
        }
        let unreachable_b = builder.create_block();
        switch.emit(&mut builder, selected, unreachable_b);
        builder.switch_to_block(unreachable_b);
        builder.seal_block(unreachable_b);
        builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);

        for (block, route) in blocks.into_iter().zip(routes) {
            builder.switch_to_block(block);
            builder.seal_block(block);
            let agent = ir.agents.iter().find(|agent| agent.name == route.handler).ok_or_else(|| {
                CodegenError::cranelift(format!("the handler of route `{}` is missing from the lowered program", route.label()), span)
            })?;
            let func_id = *func_ids_by_def.get(&agent.id).expect("every agent is declared before the route runner's main");
            emit_route_run(&mut builder, module, runtime, agent, func_id, route.page, route.action.is_some(), route.approval.is_some())?;
            let zero = builder.ins().iconst(I32, 0);
            builder.ins().return_(&[zero]);
        }
        builder.finalize();
    }
    define_function_with_stack_maps(module, main_id, &mut ctx, runtime, span, "main")
}

/// The plan of `ty`, as the three words a runtime call takes.
fn plan_words(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs, ty: &Type, span: Span) -> Result<[ClValue; 3], CodegenError> {
    let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    Ok([plan, plan_len, table])
}

/// Decode the handler's arguments, call it as a run, and print its answer.
fn emit_route_run(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    agent: &IrAgent,
    func_id: FuncId,
    page: bool,
    action: bool,
    holds: bool,
) -> Result<(), CodegenError> {
    let mut args = Vec::with_capacity(agent.params.len());
    // An action's input parameters are numbered with its callers left out,
    // as the runner's table lists them.
    let mut input = 0i64;
    let callers = runtime.caller_params.get(&agent.id).cloned().unwrap_or_default();
    for (position, param) in agent.params.iter().enumerate() {
        let words = plan_words(builder, module, runtime, &param.ty, param.span)?;
        let bits = if action && !callers.contains(&position) {
            let index = builder.ins().iconst(I64, input);
            input += 1;
            let read = module.declare_func_in_func(runtime.action_input, builder.func);
            let call = builder.ins().call(read, &[index, words[0], words[1], words[2]]);
            builder.inst_results(call)[0]
        } else {
            let read = match param.name.as_str() {
                // An action's caller parameter is the verified caller,
                // whatever the action names it.
                _ if action => runtime.route_actor,
                "path" => runtime.route_path,
                "query" => runtime.route_query,
                "body" => runtime.route_body,
                // The verified caller; under `requires anyone`, an
                // `Option<Caller>` that is `None` when nobody is signed in
                // (docs/proposals/a-public-page-knows-who-is-signed-in.md).
                "actor" => runtime.route_actor,
                other => {
                    return Err(CodegenError::not_supported(
                        format!("a route handler's `{other}` argument in a built server"),
                        param.span,
                    ))
                }
            };
            let read = module.declare_func_in_func(read, builder.func);
            let call = builder.ins().call(read, &words);
            builder.inst_results(call)[0]
        };
        // A request that can wait for approval is held as its handler's
        // arguments, so each is kept as it was decoded.
        if holds {
            let hold = module.declare_func_in_func(runtime.route_hold_argument, builder.func);
            builder.ins().call(hold, &[bits, words[0], words[1], words[2]]);
        }
        args.push(match cl_type_for(&param.ty, param.span)? {
            I8 => builder.ins().ireduce(I8, bits),
            F64 => builder.ins().bitcast(F64, MemFlags::new(), bits),
            _ => bits,
        });
    }
    // The input is decoded: the call is admitted and recorded for its
    // person before the body runs.
    if action {
        let begin = module.declare_func_in_func(runtime.action_begin, builder.func);
        builder.ins().call(begin, &[]);
    }
    // The same request already waiting for approval joins it and is
    // answered, and the handler never runs: what it does before its
    // `approve` is not done a second time.
    if holds {
        let join = module.declare_func_in_func(runtime.route_join_waiting, builder.func);
        builder.ins().call(join, &[]);
    }
    let results = super::entry::emit_traced_agent_call_results(builder, module, runtime, agent, func_id, &args, true)?;
    let result = *results
        .first()
        .ok_or_else(|| CodegenError::cranelift(format!("route handler `{}` answers nothing", agent.name), agent.span))?;
    // A page handler returns, beside its page, the refusal it was returned
    // with (`return status 422 <page>`), 0 for none.
    let page_status = match (page, results.get(1)) {
        (true, Some(status)) => *status,
        _ => builder.ins().iconst(I64, 0),
    };
    // A stream is answered item by item as Server-Sent Events (NR-4), and
    // released once read; the run records it as `Nothing`, as nothing of
    // it is held whole.
    if let Type::Stream(item) = &agent.return_ty {
        let [plan, plan_len, table] = plan_words(builder, module, runtime, item, agent.span)?;
        let counted = builder.ins().iconst(I64, i64::from(is_refcounted_type(item)));
        let streamed = module.declare_func_in_func(runtime.route_streamed, builder.func);
        builder.ins().call(streamed, &[result, plan, plan_len, table, counted]);
        emit_release(builder, module, runtime, result);
        let nothing = builder.ins().iconst(I64, 0);
        super::entry::emit_trace_run_completed(builder, module, runtime, &Type::Nothing, nothing, agent.span)?;
        return Ok(());
    }
    let word = match builder.func.dfg.value_type(result) {
        I8 => builder.ins().uextend(I64, result),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), result),
        _ => result,
    };
    let [plan, plan_len, table] = plan_words(builder, module, runtime, &agent.return_ty, agent.span)?;
    // The status a returned error is answered with, an action's and a
    // route's alike, or 0 when the handler cannot return one.
    let error_status = builder.ins().iconst(I64, i64::from(runtime.returned_error_statuses.get(&agent.id).copied().unwrap_or(0)));
    if action {
        // An action's answer ends its call's record, then is printed.
        let answered = module.declare_func_in_func(runtime.action_answered, builder.func);
        builder.ins().call(answered, &[word, plan, plan_len, table, error_status]);
    } else {
        let page = builder.ins().iconst(I64, i64::from(page));
        let answered = module.declare_func_in_func(runtime.route_answered, builder.func);
        builder.ins().call(answered, &[word, plan, plan_len, table, page, page_status, error_status]);
    }
    let (shown_ty, shown) = super::entry::shown_result(builder, module, runtime, &agent.return_ty, result);
    super::entry::emit_trace_run_completed(builder, module, runtime, shown_ty, shown, agent.span)?;
    Ok(())
}
