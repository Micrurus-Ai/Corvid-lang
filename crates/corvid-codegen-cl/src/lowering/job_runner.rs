//! A compiled job runner's `main` (native durable jobs ND-2): one binary
//! that runs whichever agent its durable job names.
//!
//! The runner is bound to its job by `CORVID_JOB_QUEUE` and `CORVID_JOB_ID`
//! and reads the job's task and arguments from the queue row. `main` hands
//! the runtime a table of the program's agents (`corvid_job_select`), which
//! makes every refusal the interpreter's executor makes and answers with the
//! agent's position. `main` then decodes each argument by its parameter's
//! type through the public JSON mapping (`corvid_job_argument`), calls the
//! agent as the entry `main` calls its agent, and records the result
//! (`corvid_job_succeeded`).

use super::*;
use corvid_ir::IrFile;

/// The program's agents as a job runner sees them, taken from the program
/// as checked, before codegen lifts match arms, routes and lambdas into
/// agents of their own: what the interpreter's executor sees.
pub(crate) struct RunnerTable {
    /// The table `corvid_job_select` reads.
    pub json: String,
    /// The agents a job may name, in the table's order.
    pub runnable: Vec<RunnerEntry>,
}

/// What the runner does for a job naming one of the table's agents.
pub(crate) enum RunnerEntry {
    /// Decode its arguments and run it. `checks` holds, for each parameter
    /// whose type holds one with no JSON form, a decode plan of that type
    /// as the program writes it, which the argument is read by first.
    Run { agent: DefId, checks: Vec<Option<String>> },
    /// Decode the arguments before `index`, as the interpreter's executor
    /// does, then refuse the one at `index`, whose type has no JSON form,
    /// as it refuses it: no job can supply a `Caller` (worker tools WT-3).
    RefuseArgument { before: Vec<(Type, Span)>, index: usize, type_name: String },
}

/// The runner's table for `ir`: the agents a job may run; the actions'
/// bodies, which a job never runs; the agents native code cannot run as a
/// job, with why, `excluded` among them (worker tools WT-3); and
/// `checked_tables` and `declared_schemas`, which the runner checks
/// before it reads its job, as `corvid jobs run` does.
pub(crate) fn runner_table(
    ir: &IrFile,
    excluded: &std::collections::BTreeMap<DefId, String>,
    checked_tables: &[corvid_runtime::tables::DeclaredTable],
    declared_schemas: &corvid_runtime::tables::DeclaredSchemas,
) -> RunnerTable {
    // Which types have a native JSON form is judged on the program native
    // code lowers, as the route runner's table judges it
    // (`route_runner::runner_routes`); the table's names and words are the
    // program's as written.
    let mut judged = ir.clone();
    let _ = crate::native_program::rewrite_types(&mut judged);
    let mut agents = Vec::new();
    let mut runnable = Vec::new();
    let mut actions = Vec::new();
    let mut unsupported = Vec::new();
    for (agent, judged_agent) in ir.agents.iter().zip(&judged.agents) {
        debug_assert_eq!(agent.id, judged_agent.id, "rewriting a program's types keeps its agents in order");
        if ir.actions.iter().any(|action| action.agent == agent.id) {
            actions.push(serde_json::json!({ "name": agent.name, "job": ir.job_name(agent) }));
            continue;
        }
        // An argument whose type has no JSON form (a `Caller`, a search
        // result) is refused by the interpreter's executor, by type, once
        // the ones before it have decoded; the runner refuses it there too,
        // with the same words. Only by the program's own types: native code
        // holds a search result as a record, which has a form. A grounded
        // value and an embedding are refused in words of their own, which
        // this refusal does not write, so they stay refused by name below.
        let refused_by_type = |ty: &Type| {
            corvid_types::action_input::is_caller(ty)
                || (!corvid_public_json::has_json_form(ty) && !matches!(ty, Type::Grounded(_) | Type::Embedding(_)))
        };
        if let Some(index) = agent.params.iter().position(|param| refused_by_type(&param.ty)) {
            let read_alike = agent.params[..index].iter().all(|param| held_without_a_form(&param.ty, &ir.types).is_none());
            if read_alike && judged_agent.params[..index].iter().all(|param| super::native_edge_input_type(&param.ty, &judged.types)) {
                let params: Vec<&str> = agent.params.iter().map(|param| param.name.as_str()).collect();
                agents.push(serde_json::json!({ "name": agent.name, "job": ir.job_name(agent), "params": params }));
                runnable.push(RunnerEntry::RefuseArgument {
                    // Decoded as native code holds them (a search result is
                    // a record of its own), the types judged just above.
                    before: judged_agent.params[..index].iter().map(|param| (param.ty.clone(), param.span)).collect(),
                    index,
                    type_name: corvid_ir::type_name_among(&ir.types, &agent.params[index].ty),
                });
                continue;
            }
        }
        let refusal = excluded.get(&agent.id).cloned().or_else(|| job_boundary_refusal(agent, judged_agent, &ir.types, &judged.types));
        match refusal {
            Some(reason) => unsupported.push(serde_json::json!({ "name": agent.name, "job": ir.job_name(agent), "reason": reason })),
            None => {
                let params: Vec<&str> = agent.params.iter().map(|param| param.name.as_str()).collect();
                agents.push(serde_json::json!({ "name": agent.name, "job": ir.job_name(agent), "params": params }));
                let checks = agent.params.iter().map(|param| held_without_a_form(&param.ty, &ir.types).and_then(|_| written_type_check(&param.ty, &ir.types))).collect();
                runnable.push(RunnerEntry::Run { agent: agent.id, checks });
            }
        }
    }
    let json = serde_json::json!({ "agents": agents, "actions": actions, "unsupported": unsupported, "checked_tables": checked_tables, "declared_schemas": declared_schemas }).to_string();
    RunnerTable { json, runnable }
}

/// Why `agent` cannot run as a compiled job, or `None`: each argument is
/// decoded from public JSON and the result encoded to it, so each
/// parameter's type and the result's must have a native JSON form.
/// `judged` is `agent` as native code lowers it, whose types are judged;
/// the words name `agent`'s, as the author wrote them.
fn job_boundary_refusal(agent: &IrAgent, judged: &IrAgent, types: &[corvid_ir::IrType], judged_types: &[corvid_ir::IrType]) -> Option<String> {
    for (param, judged_param) in agent.params.iter().zip(&judged.params) {
        // One a plan can carry is read first by the program's own type, as
        // the interpreter reads it (`written_type_check`).
        if let Some(held) = held_without_a_form(&param.ty, types).filter(|_| written_type_check(&param.ty, types).is_none()) {
            return Some(format!(
                "parameter `{}` of type `{}` holds a `{}`, which has no JSON form; a built job runner does not read such an argument yet, so run this job on the interpreter (`corvid jobs run`)",
                param.name,
                corvid_ir::type_name_among(types, &param.ty),
                corvid_ir::type_name_among(types, &held)
            ));
        }
        if !super::native_edge_input_type(&judged_param.ty, judged_types) {
            return Some(format!(
                "parameter `{}` of type `{}` has no native JSON form",
                param.name,
                corvid_ir::type_name_among(types, &param.ty)
            ));
        }
    }
    if !matches!(agent.return_ty, Type::Nothing) && !super::native_edge_answer_type(&judged.return_ty, judged_types) {
        return Some(format!("its result of type `{}` has no native JSON form", corvid_ir::type_name_among(types, &agent.return_ty)));
    }
    None
}

/// A decode plan of `ty` as the program writes it, for a parameter that
/// holds a type with no JSON form, such as `List<Ranked<Note>>`; `None`
/// when a plan cannot carry what it holds. Native code holds a search
/// result as a record of its own and would read an item of one; the
/// runner first reads the argument by this plan, by the one decoder the
/// interpreter's executor uses, which reads `[]` and refuses an item at its
/// own place (`found[0]`), in its words. The plan builds nothing, so it
/// needs no shapes.
fn written_type_check(ty: &Type, types: &[corvid_ir::IrType]) -> Option<String> {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|declared| (declared.id, declared)).collect();
    let carried = corvid_public_json::plan::reachable_types(ty, &by_id).into_iter().cloned().collect();
    corvid_public_json::plan::DecodePlan { root: ty.clone(), types: carried, shapes: Default::default(), owning_maps: Vec::new() }.to_text().ok()
}

/// A type with no JSON form that `ty` holds below itself (an item of a
/// list, a record's field), or `None`. The interpreter refuses such an
/// argument at the held value's own place (`found[0]`) when one is sent,
/// and reads it when none is (`[]`); native code holds a search result
/// and the like as records of their own, which have a form, so it would
/// read what the interpreter refuses. A secret, a grounded value and an
/// embedding stay what they are in native code and are refused alike.
fn held_without_a_form(ty: &Type, types: &[corvid_ir::IrType]) -> Option<Type> {
    fn below(ty: &Type, types: &[corvid_ir::IrType], seen: &mut Vec<DefId>) -> Option<Type> {
        let parts: Vec<&Type> = match ty {
            Type::List(inner) | Type::Option(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => vec![inner],
            Type::Map(key, value) | Type::Result(key, value) => vec![key, value],
            Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => {
                if seen.contains(id) {
                    return None;
                }
                seen.push(*id);
                let declared = types.iter().find(|declared| declared.id == *id)?;
                declared.fields.iter().chain(declared.variants.iter().flat_map(|variant| &variant.fields)).map(|field| &field.ty).collect()
            }
            _ => Vec::new(),
        };
        parts.into_iter().find_map(|part| {
            let refused = !corvid_public_json::has_json_form(part) && !matches!(part, Type::Secret | Type::Grounded(_) | Type::Embedding(_));
            if refused {
                Some(part.clone())
            } else {
                below(part, types, seen)
            }
        })
    }
    below(ty, types, &mut Vec::new())
}

/// Emit the job runner's `main`: start the runtime, select the job's agent,
/// and run it.
pub(super) fn emit_job_runner_main(
    module: &mut ObjectModule,
    ir: &IrFile,
    table: &RunnerTable,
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
        // A job runner always starts the runtime: it is bound to its job
        // there.
        super::entry::emit_runtime_start(&mut builder, module, runtime, true, connector_specs, span)?;

        let table_text = super::prompt::emit_string_const(&mut builder, module, runtime, &table.json, span)?;
        let select = module.declare_func_in_func(runtime.job_select, builder.func);
        let call = builder.ins().call(select, &[table_text]);
        let selected = builder.inst_results(call)[0];
        emit_release(&mut builder, module, runtime, table_text);

        // One block per runnable agent, reached by its position; the
        // runtime answers with no other.
        let mut switch = cranelift_frontend::Switch::new();
        let agent_blocks: Vec<_> = table.runnable.iter().map(|_| builder.create_block()).collect();
        for (index, block) in agent_blocks.iter().enumerate() {
            switch.set_entry(index as u128, *block);
        }
        let unreachable_b = builder.create_block();
        switch.emit(&mut builder, selected, unreachable_b);

        builder.switch_to_block(unreachable_b);
        builder.seal_block(unreachable_b);
        builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);

        for (block, entry) in agent_blocks.into_iter().zip(&table.runnable) {
            builder.switch_to_block(block);
            builder.seal_block(block);
            match entry {
                RunnerEntry::Run { agent: agent_id, checks } => {
                    let agent = ir.agents.iter().find(|agent| agent.id == *agent_id).ok_or_else(|| {
                        CodegenError::cranelift("a job runner's agent is missing from the lowered program".to_string(), span)
                    })?;
                    let func_id = *func_ids_by_def.get(agent_id).expect("every agent is declared before the job runner's main");
                    emit_job_run(&mut builder, module, runtime, agent, checks, func_id)?;
                    let zero = builder.ins().iconst(I32, 0);
                    builder.ins().return_(&[zero]);
                }
                RunnerEntry::RefuseArgument { before, index, type_name } => {
                    for (position, (ty, param_span)) in before.iter().enumerate() {
                        let decoded = emit_job_argument(&mut builder, module, runtime, position, ty, None, *param_span)?;
                        if is_refcounted_type(ty) {
                            emit_release(&mut builder, module, runtime, decoded);
                        }
                    }
                    let name = super::prompt::emit_string_const(&mut builder, module, runtime, type_name, span)?;
                    let index = builder.ins().iconst(I64, *index as i64);
                    let refuse = module.declare_func_in_func(runtime.job_argument_without_form, builder.func);
                    builder.ins().call(refuse, &[index, name]);
                    // The refusal ends the run.
                    builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
                }
            }
        }
        builder.finalize();
    }
    define_function_with_stack_maps(module, main_id, &mut ctx, runtime, span, "main")
}

/// The selected agent's argument at `index`, decoded by the plan of `ty`,
/// after it is read by `check`, a plan of its type as the program writes
/// it, when there is one ([`written_type_check`]).
fn emit_job_argument(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    index: usize,
    ty: &Type,
    check: Option<&str>,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let index = builder.ins().iconst(I64, index as i64);
    let call = match check {
        None => {
            let argument = module.declare_func_in_func(runtime.job_argument, builder.func);
            builder.ins().call(argument, &[index, plan, plan_len, table])
        }
        Some(text) => {
            let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);
            let mut data = cranelift_module::DataDescription::new();
            data.define(text.as_bytes().to_vec().into_boxed_slice());
            let id = module.declare_anonymous_data(false, false).map_err(error)?;
            module.define_data(id, &data).map_err(error)?;
            let check = module.declare_data_in_func(id, builder.func);
            let check = builder.ins().symbol_value(I64, check);
            let check_len = builder.ins().iconst(I64, text.len() as i64);
            let argument = module.declare_func_in_func(runtime.job_argument_by_written_type, builder.func);
            builder.ins().call(argument, &[index, check, check_len, plan, plan_len, table])
        }
    };
    let bits = builder.inst_results(call)[0];
    Ok(match cl_type_for(ty, span)? {
        I8 => builder.ins().ireduce(I8, bits),
        F64 => builder.ins().bitcast(F64, MemFlags::new(), bits),
        _ => bits,
    })
}

/// Decode `agent`'s arguments, call it as a run, and record its result.
fn emit_job_run(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    agent: &IrAgent,
    checks: &[Option<String>],
    func_id: FuncId,
) -> Result<(), CodegenError> {
    let mut args = Vec::with_capacity(agent.params.len());
    for (index, param) in agent.params.iter().enumerate() {
        let check = checks.get(index).and_then(Option::as_deref);
        args.push(emit_job_argument(builder, module, runtime, index, &param.ty, check, param.span)?);
    }

    let result = super::entry::emit_traced_agent_call(builder, module, runtime, agent, func_id, &args, true)?;
    let succeeded = module.declare_func_in_func(runtime.job_succeeded, builder.func);
    match result {
        Some(value) => {
            // The result's public JSON by its declared type, a grounded
            // value with its sources, as the interpreter's executor encodes
            // it, before the trace reads the plain value out.
            let word = crate::lowering::public_json::value_word(builder, value);
            let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, &agent.return_ty, agent.span)?;
            let plan = module.declare_data_in_func(plan, builder.func);
            let plan = builder.ins().symbol_value(I64, plan);
            let plan_len = builder.ins().iconst(I64, plan_len);
            let table = module.declare_data_in_func(table, builder.func);
            let table = builder.ins().symbol_value(I64, table);
            builder.ins().call(succeeded, &[word, plan, plan_len, table]);
            let (shown_ty, shown) = super::entry::shown_result(builder, module, runtime, &agent.return_ty, value);
            super::entry::emit_trace_run_completed(builder, module, runtime, shown_ty, shown, agent.span)?;
        }
        None => {
            // An agent with no result succeeds with `null`, as the
            // interpreter encodes `Nothing`.
            let zero = builder.ins().iconst(I64, 0);
            builder.ins().call(succeeded, &[zero, zero, zero, zero]);
        }
    }
    Ok(())
}
