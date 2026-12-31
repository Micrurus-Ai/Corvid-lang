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
//!
//! A `parallel for` (NP-4) is one such arm run once per item: its body is
//! lifted into an agent taking the item and the locals the body reads,
//! the parent stores those locals in one environment with an empty slot
//! for the item, and `corvid_parallel_for` runs the entry for each item of
//! the list, at most `limit` at a time, and answers the list of results.

use super::*;
use corvid_ir::{IrFile, IrParallelArm};

/// What a group's plan is made from, and so what finds it again when the
/// group is lowered: its form, and each arm's name with the agent it
/// calls. An arm's worst case is its callee's, since lifting leaves only
/// plain locals as arguments, so two groups with one key have one plan.
///
/// The agent alone is not enough: lifting makes a new agent only for an arm
/// that is not already one call with plain locals, so a block and a
/// `parallel for` that both call `drain(s)` would share it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum GroupKey {
    /// A `parallel:` block: each arm's name and callee, in order.
    Block(Vec<(String, DefId)>),
    /// A `parallel for`: the item's name and the body's callee.
    FanOut(String, DefId),
}

/// A `parallel:` block's key, once lifting has made each arm one call.
fn block_key(arms: &[IrParallelArm]) -> Option<GroupKey> {
    arms.iter().map(|arm| Some((arm.name.clone(), arm_callee(arm)?))).collect::<Option<_>>().map(GroupKey::Block)
}

/// A `parallel for`'s key, once lifting has made its body one call.
fn fan_out_key(var_name: &str, body: &IrExpr) -> Option<GroupKey> {
    Some(GroupKey::FanOut(var_name.to_string(), crate::outage_lift::lifted_call(body)?))
}

/// Each group's plan, as the runtime reads it: each arm's name, worst-case
/// cost and reversibility, from the one profile walk the interpreter uses
/// too.
pub(super) fn group_plans(ir: &IrFile) -> HashMap<GroupKey, String> {
    let mut plans = HashMap::new();
    for agent in &ir.agents {
        collect_plans(ir, &agent.body, &mut plans);
    }
    collect_fan_out_plans(ir, &mut plans);
    plans
}

fn collect_plans(ir: &IrFile, block: &corvid_ir::IrBlock, plans: &mut HashMap<GroupKey, String>) {
    for stmt in &block.stmts {
        match stmt {
            IrStmt::Parallel { arms, .. } => {
                let Some(key) = block_key(arms) else { continue };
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

/// Each `parallel for`'s plan: the item's name and the body's worst case
/// for one item, whose exact cost the runtime multiplies by the number of
/// items before any starts, as the interpreter does.
fn collect_fan_out_plans(ir: &IrFile, plans: &mut HashMap<GroupKey, String>) {
    corvid_ir::for_each_expr(ir, &mut |_, expr| {
        let IrExprKind::ParallelFor { var_name, body, .. } = &expr.kind else { return };
        let Some(key) = fan_out_key(var_name, body) else { return };
        let profile = corvid_ir::parallel_profile::arm_effect_profile(ir, body);
        let arm = serde_json::json!({
            "name": var_name,
            "cost": profile.cost.to_float(),
            "cost_exact": profile.cost.to_string(),
            "reversible": profile.reversible,
        });
        plans.insert(key, serde_json::json!({ "form": "fan_out", "var": var_name, "arms": [arm] }).to_string());
    });
}

/// The agent an arm calls, once lifting has made it one call with plain
/// locals as its arguments.
fn arm_callee(arm: &IrParallelArm) -> Option<DefId> {
    crate::outage_lift::lifted_call(&arm.call)
}

/// The plan text `text` in the program's read-only data, as the address
/// and length the runtime reads.
fn plan_data(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    text: &str,
    span: Span,
) -> Result<(ClValue, ClValue), CodegenError> {
    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);
    let mut data = DataDescription::new();
    data.define(text.as_bytes().to_vec().into_boxed_slice());
    let id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(id, &data).map_err(error)?;
    let symbol = module.declare_data_in_func(id, builder.func);
    Ok((builder.ins().symbol_value(I64, symbol), builder.ins().iconst(I64, text.len() as i64)))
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
    let mut values = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let layout = cl_type_for(&arg.ty, arg.span)?;
        let value = inner.ins().load(layout, MemFlags::trusted(), env, (index * 8) as i32);
        if is_refcounted_type(&arg.ty) {
            inner.declare_value_needs_stack_map(value);
            // The parent keeps its own reference until the join, so the
            // agent gets one of its own: the ownership pass makes an agent
            // end every parameter itself, moving it into what it returns or
            // dropping it, one it never reads included, whatever was
            // inferred for a direct caller.
            emit_retain(&mut inner, module, runtime, value);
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
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<(), CodegenError> {
    let callees: Vec<DefId> = arms
        .iter()
        .map(|arm| {
            arm_callee(arm).ok_or_else(|| {
                CodegenError::cranelift(format!("parallel arm `{}` was not lifted into an agent", arm.name), arm.span)
            })
        })
        .collect::<Result<_, _>>()?;
    let plan_text = block_key(arms)
        .and_then(|key| runtime.parallel_plans.get(&key))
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

    let (plan, plan_len) = plan_data(builder, module, &plan_text, span)?;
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
                var
            }
        };
        builder.def_var(var, value);
    }
    Ok(())
}

/// Lowers a `parallel for`: runs its body for each item through the
/// runtime and answers the list of results, in the items' order. A failed
/// item leaves a null answer nothing reads: the test the expansion placed
/// after the fan-out unwinds first.
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_fan_out(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let IrExprKind::ParallelFor { var_local, var_name, iterable, limit, body } = &expr.kind else {
        unreachable!("the caller matched a `parallel for`")
    };
    let span = expr.span;
    let checked = runtime.outage_checked.replace(false);
    // Lifting reaches a fan-out wherever a failing call is hoisted from;
    // one anywhere else is refused by name, as the tier picker refuses it.
    let Some(callee) = crate::outage_lift::lifted_call(body) else {
        return Err(CodegenError::not_supported(
            "a `parallel for` inside a lambda runs on the interpreter only",
            span,
        ));
    };
    let IrExprKind::Local { local_id: items_local, name: items_name } = &iterable.kind else {
        return Err(CodegenError::cranelift("a `parallel for`'s items were not bound to a name", span));
    };
    let plan_text = fan_out_key(var_name, body)
        .and_then(|key| runtime.parallel_plans.get(&key))
        .ok_or_else(|| CodegenError::cranelift("a `parallel for` has no plan", span))?
        .clone();
    let Type::List(element) = &expr.ty else {
        return Err(CodegenError::cranelift("a `parallel for`'s value is not a list", span));
    };
    let info = *runtime.list_typeinfos.get(element.as_ref()).ok_or_else(|| {
        CodegenError::cranelift(format!("missing list element typeinfo for {}", runtime.type_name(element)), span)
    })?;

    let arm = IrParallelArm { name: var_name.clone(), local_id: *var_local, call: (**body).clone(), span };
    let entry = define_arm_entry(&arm, callee, func_ids_by_def, module, runtime)?;

    // One environment for every item: the locals the body reads, with the
    // item's slot left for the runtime to fill for each run.
    let IrExprKind::Call { args, .. } = &body.kind else { unreachable!("a lifted body is a call") };
    let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(
        clir::StackSlotKind::ExplicitSlot,
        (args.len().max(1) * 8) as u32,
        3,
    ));
    let mut item_slot = -1i64;
    for (index, arg) in args.iter().enumerate() {
        let IrExprKind::Local { local_id, name } = &arg.kind else { unreachable!("a lifted body's arguments are locals") };
        let bits = if local_id == var_local {
            item_slot = index as i64;
            builder.ins().iconst(I64, 0)
        } else {
            let (var, ty) = *env
                .get(local_id)
                .ok_or_else(|| CodegenError::cranelift(format!("no variable for local `{name}` in a `parallel for`"), arg.span))?;
            let value = builder.use_var(var);
            to_bits(builder, value, ty)
        };
        builder.ins().stack_store(bits, slot, (index * 8) as i32);
    }
    let env_ptr = builder.ins().stack_addr(I64, slot, 0);
    let env_len = builder.ins().iconst(I64, args.len() as i64);
    let item_slot = builder.ins().iconst(I64, item_slot);

    let (items_var, _) = *env
        .get(items_local)
        .ok_or_else(|| CodegenError::cranelift(format!("no variable for local `{items_name}` in a `parallel for`"), iterable.span))?;
    let items = builder.use_var(items_var);
    let limit = super::expr::lower_expr(builder, limit, current_return_ty, env, func_ids_by_def, module, runtime)?;

    let (plan, plan_len) = plan_data(builder, module, &plan_text, span)?;
    let entry = module.declare_func_in_func(entry, builder.func);
    let entry = builder.ins().func_addr(I64, entry);
    let info = module.declare_data_in_func(info, builder.func);
    let info = builder.ins().symbol_value(I64, info);
    let counted = builder.ins().iconst(I64, i64::from(is_refcounted_type(element)));
    let run = module.declare_func_in_func(runtime.parallel_for, builder.func);
    let call = builder.ins().call(run, &[plan, plan_len, entry, env_ptr, env_len, item_slot, items, limit, info, counted]);
    let results = builder.inst_results(call)[0];
    builder.declare_value_needs_stack_map(results);
    super::expr::emit_outage_stop_unless_checked(builder, module, runtime, checked);
    Ok(results)
}
