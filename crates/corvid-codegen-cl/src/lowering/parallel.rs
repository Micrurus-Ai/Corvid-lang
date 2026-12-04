//! Native `parallel:` blocks (native parallel arms NP-3c; see
//! `docs/proposals/native-parallel-arms.md`).
//!
//! Before lowering, `outage_lift` makes every arm one call of an agent with
//! the locals the arm reads as its arguments, so an arm's own arguments,
//! failures and ownership are an ordinary agent's. Here each arm gets an
//! entry function with the one signature the runtime calls,
//! `fn(env, out)`: it loads the arm's locals from `env`, gives the agent
//! each argument the way any agent call does, calls it, and writes the
//! result's 64 bits to `out`. The parent stores each arm's locals in a
//! stack slot, hands the arms to `corvid_parallel_run`, and binds each
//! arm's name from the results. The parent's locals are only borrowed by
//! the arms (`dataflow::cfg` reads them without consuming them) and are
//! dropped after the block, as usual.
//!
//! The runtime raises the first failed arm's outage in this agent's own
//! slot, and the expansion pass follows the block with the test that
//! unwinds it, as after any failing call.

use super::*;
use corvid_ir::{IrFile, IrParallelArm};

/// Each `parallel:` block's plan, as the runtime reads it: each arm's
/// name, worst-case cost and reversibility, from the one profile walk the
/// interpreter uses too. Keyed by the agent the block's first arm calls,
/// which lifting makes unique to that block.
pub(super) fn group_plans(ir: &IrFile) -> HashMap<DefId, String> {
    let mut plans = HashMap::new();
    for agent in &ir.agents {
        collect_plans(ir, &agent.body, &mut plans);
    }
    plans
}

fn collect_plans(ir: &IrFile, block: &corvid_ir::IrBlock, plans: &mut HashMap<DefId, String>) {
    for stmt in &block.stmts {
        match stmt {
            IrStmt::Parallel { arms, .. } => {
                let Some(key) = arms.first().and_then(|arm| arm_callee(arm)) else { continue };
                let calls: Vec<&IrExpr> = arms.iter().map(|arm| &arm.call).collect();
                let (_, profiles) = corvid_ir::parallel_profile::block_effect_profile(ir, &calls);
                let arms: Vec<serde_json::Value> = arms
                    .iter()
                    .zip(&profiles)
                    .map(|(arm, profile)| {
                        serde_json::json!({ "name": arm.name, "cost": profile.cost.to_float(), "reversible": profile.reversible })
                    })
                    .collect();
                plans.insert(key, serde_json::json!({ "form": "block", "arms": arms }).to_string());
            }
            IrStmt::If { then_block, else_block, .. } => {
                collect_plans(ir, then_block, plans);
                if let Some(block) = else_block {
                    collect_plans(ir, block, plans);
                }
            }
            IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => {
                collect_plans(ir, body, plans)
            }
            _ => {}
        }
    }
}

/// The agent an arm calls, once lifting has made it one call with plain
/// locals as its arguments.
fn arm_callee(arm: &IrParallelArm) -> Option<DefId> {
    match &arm.call.kind {
        IrExprKind::Call { kind: IrCallKind::Agent { def_id }, args, .. }
            if args.iter().all(|a| matches!(a.kind, IrExprKind::Local { .. })) =>
        {
            Some(*def_id)
        }
        _ => None,
    }
}

/// The 64 bits a value of `ty` travels as between an arm and its parent.
fn to_bits(builder: &mut FunctionBuilder, value: ClValue, ty: clir::Type) -> ClValue {
    if ty == F64 {
        builder.ins().bitcast(I64, MemFlags::new(), value)
    } else if ty == I64 {
        value
    } else {
        builder.ins().uextend(I64, value)
    }
}

fn from_bits(builder: &mut FunctionBuilder, bits: ClValue, ty: clir::Type) -> ClValue {
    if ty == F64 {
        builder.ins().bitcast(F64, MemFlags::new(), bits)
    } else if ty == I64 {
        bits
    } else {
        builder.ins().ireduce(ty, bits)
    }
}

/// Defines one arm's entry function, `fn(env, out)`, which calls the arm's
/// agent with the locals stored in `env` and writes its result to `out`.
fn define_arm_entry(
    arm: &IrParallelArm,
    callee: DefId,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<FuncId, CodegenError> {
    let span = arm.span;
    let IrExprKind::Call { args, .. } = &arm.call.kind else { unreachable!("a lifted arm is a call") };
    let callee_id = *func_ids_by_def
        .get(&callee)
        .ok_or_else(|| CodegenError::cranelift(format!("parallel arm `{}` calls an undeclared agent", arm.name), span))?;
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(I64));
    sig.params.push(AbiParam::new(I64));
    let func = module.declare_anonymous_function(&sig).map_err(|e| CodegenError::cranelift(e.to_string(), span))?;
    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, func.as_u32()), sig);
    let mut builder_ctx = FunctionBuilderContext::new();
    let mut inner = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
    let entry = inner.create_block();
    inner.append_block_params_for_function_params(entry);
    inner.switch_to_block(entry);
    inner.seal_block(entry);
    let params = inner.block_params(entry).to_vec();
    let (env, out) = (params[0], params[1]);
    let borrows = runtime.agent_borrow_sigs.get(&callee);
    let mut values = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let layout = cl_type_for(&arg.ty, arg.span)?;
        let value = inner.ins().load(layout, MemFlags::trusted(), env, (index * 8) as i32);
        if is_refcounted_type(&arg.ty) {
            inner.declare_value_needs_stack_map(value);
            // The parent keeps its own reference until the join, so a
            // parameter the agent owns gets one of its own, as any agent
            // call gives it; a borrowed one is passed as it is.
            let borrowed = borrows
                .and_then(|sig| sig.get(index))
                .is_some_and(|slot| matches!(slot, corvid_ir::ParamBorrow::Borrowed));
            if !borrowed {
                emit_retain(&mut inner, module, runtime, value);
            }
        }
        values.push(value);
    }
    let target = module.declare_func_in_func(callee_id, inner.func);
    let call = inner.ins().call(target, &values);
    if !matches!(arm.call.ty, Type::Nothing) {
        let result = inner.inst_results(call)[0];
        let bits = to_bits(&mut inner, result, cl_type_for(&arm.call.ty, span)?);
        inner.ins().store(MemFlags::trusted(), bits, out, 0);
    }
    inner.ins().return_(&[]);
    inner.finalize();
    define_function_with_stack_maps(module, func, &mut ctx, runtime, span, "parallel arm")?;
    Ok(func)
}

/// Lowers a `parallel:` block: runs its arms through the runtime and binds
/// each arm's name to its result.
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_parallel(
    builder: &mut FunctionBuilder,
    arms: &[IrParallelArm],
    span: Span,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    scope_stack: &mut [Vec<(LocalId, Variable)>],
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<(), CodegenError> {
    if !runtime.dup_drop_enabled {
        return Err(CodegenError::not_supported(
            "a `parallel:` block compiles natively only under the unified ownership pass",
            span,
        ));
    }
    let callees: Vec<DefId> = arms
        .iter()
        .map(|arm| {
            arm_callee(arm).ok_or_else(|| {
                CodegenError::cranelift(format!("parallel arm `{}` was not lifted into an agent", arm.name), arm.span)
            })
        })
        .collect::<Result<_, _>>()?;
    let plan_text = runtime
        .parallel_plans
        .get(&callees[0])
        .ok_or_else(|| CodegenError::cranelift("a `parallel:` block has no plan", span))?
        .clone();

    // One environment per arm: the locals its agent takes, in order.
    let mut entries = Vec::with_capacity(arms.len());
    let mut envs = Vec::with_capacity(arms.len());
    for (arm, callee) in arms.iter().zip(&callees) {
        entries.push(define_arm_entry(arm, *callee, func_ids_by_def, module, runtime)?);
        let IrExprKind::Call { args, .. } = &arm.call.kind else { unreachable!() };
        let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(
            clir::StackSlotKind::ExplicitSlot,
            (args.len().max(1) * 8) as u32,
            3,
        ));
        for (index, arg) in args.iter().enumerate() {
            let IrExprKind::Local { local_id, name } = &arg.kind else { unreachable!() };
            let (var, ty) = *env
                .get(local_id)
                .ok_or_else(|| CodegenError::cranelift(format!("no variable for local `{name}` in a parallel arm"), arg.span))?;
            let value = builder.use_var(var);
            let bits = to_bits(builder, value, ty);
            builder.ins().stack_store(bits, slot, (index * 8) as i32);
        }
        envs.push(builder.ins().stack_addr(I64, slot, 0));
    }
    let pointers = |builder: &mut FunctionBuilder, values: &[ClValue]| {
        let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(
            clir::StackSlotKind::ExplicitSlot,
            (values.len().max(1) * 8) as u32,
            3,
        ));
        for (index, value) in values.iter().enumerate() {
            builder.ins().stack_store(*value, slot, (index * 8) as i32);
        }
        builder.ins().stack_addr(I64, slot, 0)
    };
    let entry_addresses: Vec<ClValue> = entries
        .iter()
        .map(|func| {
            let target = module.declare_func_in_func(*func, builder.func);
            builder.ins().func_addr(I64, target)
        })
        .collect();
    let arms_ptr = pointers(builder, &entry_addresses);
    let envs_ptr = pointers(builder, &envs);
    let results = builder.create_sized_stack_slot(clir::StackSlotData::new(
        clir::StackSlotKind::ExplicitSlot,
        (arms.len().max(1) * 8) as u32,
        3,
    ));
    let results_ptr = builder.ins().stack_addr(I64, results, 0);

    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);
    let mut plan_data = DataDescription::new();
    plan_data.define(plan_text.clone().into_bytes().into_boxed_slice());
    let plan_id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(plan_id, &plan_data).map_err(error)?;
    let plan = module.declare_data_in_func(plan_id, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_text.len() as i64);
    let count = builder.ins().iconst(I64, arms.len() as i64);
    let run = module.declare_func_in_func(runtime.parallel_run, builder.func);
    builder.ins().call(run, &[plan, plan_len, count, arms_ptr, envs_ptr, results_ptr]);

    // Bind each arm's name. A failed or cancelled arm left zero bits, which
    // nothing reads: the test after the block unwinds first.
    for (index, arm) in arms.iter().enumerate() {
        let layout = cl_type_for(&arm.call.ty, arm.span)?;
        let bits = builder.ins().stack_load(I64, results, (index * 8) as i32);
        let value = from_bits(builder, bits, layout);
        let refcounted = is_refcounted_type(&arm.call.ty);
        if refcounted {
            builder.declare_value_needs_stack_map(value);
        }
        let var = match env.get(&arm.local_id) {
            Some(&(var, _)) => var,
            None => {
                let var = runtime.declare_variable(builder, layout);
                env.insert(arm.local_id, (var, layout));
                if refcounted {
                    if let Some(top) = scope_stack.last_mut() {
                        top.push((arm.local_id, var));
                    }
                }
                var
            }
        };
        builder.def_var(var, value);
    }
    Ok(())
}
