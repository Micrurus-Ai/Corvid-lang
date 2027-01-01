use super::*;

#[derive(Clone, Copy)]
pub(super) enum BlockOutcome {
    Normal,
    Terminated,
}

pub(super) fn emit_function_return(
    builder: &mut FunctionBuilder,
    value: ClValue,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) {
    emit_page_return(builder, value, None, module, runtime);
}

/// [`emit_function_return`], for a return that may carry the refusal a
/// page is sent with (`return status 422 <page>`). A page handler returns
/// its page and that status, 0 for none; any other function only its value.
fn emit_page_return(
    builder: &mut FunctionBuilder,
    value: ClValue,
    status: Option<u16>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) {
    for &value in runtime.return_temporaries.borrow().iter().rev() {
        emit_release(builder, module, runtime, value);
    }
    roll_back_open_block(builder, module, runtime);
    leave_agent_frame(builder, module, runtime);
    if runtime.returns_page_status.get() {
        let status = builder.ins().iconst(I64, i64::from(status.unwrap_or(0)));
        builder.ins().return_(&[value, status]);
    } else {
        builder.ins().return_(&[value]);
    }
}

/// A return inside an `atomic:` block, which only a `?` makes (the checker
/// refuses a plain `return` there), leaves it through an error: its writes
/// are undone, as the interpreter undoes them.
fn roll_back_open_block(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    if runtime.in_atomic_block.get() {
        let rollback = module.declare_func_in_func(runtime.table_rollback, builder.func);
        builder.ins().call(rollback, &[]);
    }
}

/// An agent's return leaves its trace frame (native agent nesting NN-1).
/// An action holding its `@approval`'s declared risk lets it go too.
fn leave_agent_frame(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    if runtime.holds_declared_risk.get() {
        let leave = module.declare_func_in_func(runtime.declared_risk_leave, builder.func);
        builder.ins().call(leave, &[]);
    }
    if runtime.in_agent_body.get() {
        let leave = module.declare_func_in_func(runtime.agent_leave, builder.func);
        builder.ins().call(leave, &[]);
    }
    if runtime.in_row_scope.get() {
        let end = module.declare_func_in_func(runtime.row_scope_end, builder.func);
        builder.ins().call(end, &[]);
    }
}

pub(super) fn emit_function_return_void(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) {
    for &value in runtime.return_temporaries.borrow().iter().rev() {
        emit_release(builder, module, runtime, value);
    }
    roll_back_open_block(builder, module, runtime);
    leave_agent_frame(builder, module, runtime);
    builder.ins().return_(&[]);
}

pub(super) fn lower_block(
    builder: &mut FunctionBuilder,
    block: &IrBlock,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    for stmt in &block.stmts {
        match lower_stmt(
            builder,
            stmt,
            current_return_ty,
            env,
            loop_stack,
            func_ids_by_def,
            module,
            runtime,
        )? {
            BlockOutcome::Terminated => return Ok(BlockOutcome::Terminated),
            BlockOutcome::Normal => {}
        }
    }
    Ok(BlockOutcome::Normal)
}

fn lower_stmt(
    builder: &mut FunctionBuilder,
    stmt: &IrStmt,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    // In a library the expansion tests the slot after an assignment that
    // can fail, so its failures are held rather than stopping (LF-3c).
    let tested = runtime.outage_plan.assignment_can_fail(stmt);
    // Whether the next arithmetic or list-index check holds; cleared after
    // each, so a check that consumed nothing never leaks into later code.
    let hold_next = |held: bool| runtime.arith_held.set(tested && held);
    if let Some((id, keys, value, element)) = crate::native_indexed_assignment(stmt) {
        let IrStmt::Assign { root_ty, op, span, .. } = stmt else { unreachable!() };
        let (var, _) = env.get(&id).copied().ok_or_else(|| CodegenError::cranelift("unbound indexed assignment target", *span))?;
        let mut indices = Vec::with_capacity(keys.len());
        for key in &keys {
            let lowered = lower_expr(builder, key, current_return_ty, env, func_ids_by_def, module, runtime)?;
            // A grounded index chooses the slot by its number; the slot
            // holds what the list holds, so its sources go no further.
            indices.push(if crate::grounded_scalar(&key.ty) {
                super::expr::take_grounded_number(builder, module, runtime, lowered, super::expr::ungrounded(&key.ty))
            } else {
                lowered
            });
        }
        let index = indices.pop().expect("indexed assignment has at least one index");
        let mut item = lower_expr(builder, value, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let mut container = builder.use_var(var);
        for outer_index in indices {
            hold_next(true);
            let slot = super::expr::checked_list_slot(builder, module, runtime, container, outer_index, *span);
            hold_next(false);
            container = builder.ins().load(I64, MemFlags::trusted(), slot, 0);
        }
        if matches!(root_ty, Type::List(_)) {
            // A held index out of bounds writes a stand-in slot; a heap
            // item stored there is released, since no list owns it.
            let in_bounds = if tested && is_refcounted_type(element) {
                let length = builder.ins().load(I64, MemFlags::trusted(), container, 0);
                Some(builder.ins().icmp(IntCC::UnsignedLessThan, index, length))
            } else {
                None
            };
            // Either operand can grow the list. Resolve the buffer only after both calls.
            hold_next(true);
            let slot = super::expr::checked_list_slot(builder, module, runtime, container, index, *span);
            hold_next(false);
            if let Some(op) = op.filter(|_| crate::assignment::combined_by_a_call(element)) {
                // The slot's text is borrowed for the call; storing the
                // result below releases it. A held index past the end
                // gives a zeroed stand-in slot, which holds no text to
                // call with: no call is made there, and the release of
                // what the stand-in was given lets the right side go.
                match in_bounds {
                    Some(in_bounds) => {
                        let combine = builder.create_block();
                        let after = builder.create_block();
                        builder.append_block_param(after, I64);
                        // An `Int` right side is no text to release:
                        // the stand-in keeps nothing then.
                        let kept = if is_refcounted_type(&value.ty) { item } else { builder.ins().iconst(I64, 0) };
                        builder.ins().brif(in_bounds, combine, &[], after, &[kept.into()]);
                        builder.switch_to_block(combine);
                        builder.seal_block(combine);
                        let old = builder.ins().load(I64, MemFlags::trusted(), slot, 0);
                        let combined = combine_held(builder, module, runtime, tested, op, element, &value.ty, old, item, *span)?;
                        builder.ins().jump(after, &[combined.into()]);
                        builder.switch_to_block(after);
                        builder.seal_block(after);
                        item = builder.block_params(after)[0];
                    }
                    None => {
                        let old = builder.ins().load(I64, MemFlags::trusted(), slot, 0);
                        item = combine_held(builder, module, runtime, tested, op, element, &value.ty, old, item, *span)?;
                    }
                }
            } else if let Some(op) = op {
                let layout = cl_type_for(element, *span)?;
                let old = builder.ins().load(layout, MemFlags::trusted(), slot, 0);
                hold_next(true);
                item = lower_binop_strict(builder, *op, old, item, *span, module, runtime)?;
                hold_next(false);
            } else if *element == Type::Float && value.ty == Type::Int {
                item = builder.ins().fcvt_from_sint(F64, item);
            }
            if is_refcounted_type(element) {
                let previous = builder.ins().load(I64, MemFlags::trusted(), slot, 0);
                builder.ins().store(MemFlags::trusted(), item, slot, 0);
                emit_release(builder, module, runtime, previous);
                if let Some(in_bounds) = in_bounds {
                    let orphan = builder.create_block();
                    let after = builder.create_block();
                    builder.ins().brif(in_bounds, after, &[], orphan, &[]);
                    builder.switch_to_block(orphan);
                    builder.seal_block(orphan);
                    emit_release(builder, module, runtime, item);
                    builder.ins().jump(after, &[]);
                    builder.switch_to_block(after);
                    builder.seal_block(after);
                }
            } else {
                builder.ins().store(MemFlags::trusted(), item, slot, 0);
            }
        } else {
            let index = super::expr::map_key_slot(builder, index);
            if let Some(op) = op {
                let require = module.declare_func_in_func(runtime.map_require_int, builder.func);
                // A missing key is held, and the value read is 0 (LF-3c).
                if tested {
                    super::expr::set_runtime_may_hold(builder, module, runtime, true);
                }
                let call = builder.ins().call(require, &[container, index]);
                if tested {
                    super::expr::set_runtime_may_hold(builder, module, runtime, false);
                }
                let old = builder.inst_results(call)[0];
                if crate::assignment::combined_by_a_call(element) {
                    // The value is borrowed for the call, and the set
                    // below releases it. A held missing key reads 0, no
                    // text to call with: no call is made, and the held
                    // path below lets the right side go.
                    if tested {
                        let combine = builder.create_block();
                        let after = builder.create_block();
                        builder.append_block_param(after, I64);
                        let kept = if is_refcounted_type(&value.ty) { item } else { builder.ins().iconst(I64, 0) };
                        builder.ins().brif(old, combine, &[], after, &[kept.into()]);
                        builder.switch_to_block(combine);
                        builder.seal_block(combine);
                        let combined = combine_held(builder, module, runtime, tested, *op, element, &value.ty, old, item, *span)?;
                        builder.ins().jump(after, &[combined.into()]);
                        builder.switch_to_block(after);
                        builder.seal_block(after);
                        item = builder.block_params(after)[0];
                    } else {
                        item = combine_held(builder, module, runtime, tested, *op, element, &value.ty, old, item, *span)?;
                    }
                } else {
                    hold_next(true);
                    item = lower_binop_strict(builder, *op, old, item, *span, module, runtime)?;
                    hold_next(false);
                }
            }
            let set = module.declare_func_in_func(runtime.map_set, builder.func);
            if tested && op.is_some() {
                // A held failure leaves the map as it was, since its
                // aliases see each update; the key it would have taken is
                // released instead (LF-3c).
                let flag = module.declare_data_in_func(runtime.outage_flag, builder.func);
                let address = builder.ins().symbol_value(I64, flag);
                let held = builder.ins().load(clir::types::I8, MemFlags::trusted(), address, 0);
                let store = builder.create_block();
                let skip = builder.create_block();
                let after = builder.create_block();
                builder.ins().brif(held, skip, &[], store, &[]);
                builder.switch_to_block(skip);
                builder.seal_block(skip);
                // A key held as its value has no reference to release.
                if keys.last().is_some_and(|key| is_refcounted_type(&key.ty)) {
                    emit_release(builder, module, runtime, index);
                }
                // A text value made for the slot, or the right side kept
                // when no call was made, is not stored: let it go.
                if is_refcounted_type(element) {
                    emit_release(builder, module, runtime, item);
                }
                builder.ins().jump(after, &[]);
                builder.switch_to_block(store);
                builder.seal_block(store);
                builder.ins().call(set, &[container, index, item]);
                builder.ins().jump(after, &[]);
                builder.switch_to_block(after);
                builder.seal_block(after);
            } else {
                builder.ins().call(set, &[container, index, item]);
            }
        }
        return Ok(BlockOutcome::Normal);
    }
    match stmt {
        // A streaming agent hands its item to the reader (NS-6b); the
        // outage expansion tests after it.
        IrStmt::Yield { value, .. } => {
            let item = lower_expr(builder, value, current_return_ty, env, func_ids_by_def, module, runtime)?;
            super::streaming::lower_yield(builder, module, runtime, item);
            Ok(BlockOutcome::Normal)
        }
        IrStmt::Assign { local_id, op: Some(op), value, span, .. }
            if crate::native_local_compound(stmt) => {
                let rhs = lower_expr(builder, value, current_return_ty, env, func_ids_by_def, module, runtime)?;
                let (var, _) = env.get(local_id).ok_or_else(|| CodegenError::cranelift("unbound local assignment target", *span))?;
                let old = builder.use_var(*var);
                hold_next(true);
                let result = lower_binop_strict(builder, *op, old, rhs, *span, module, runtime);
                hold_next(false);
                builder.def_var(*var, result?);
                Ok(BlockOutcome::Normal)
            }
        IrStmt::Assign { local_id, root_ty, path, op, value, span, .. }
            if crate::native_record_assignment(stmt) => {
                // The RHS can replace a nested record, so resolve the path afterwards.
                let mut rhs = lower_expr(builder, value, current_return_ty, env, func_ids_by_def, module, runtime)?;
                let (var, _) = env.get(local_id).ok_or_else(|| CodegenError::cranelift("unbound record", *span))?;
                let mut record = builder.use_var(*var);
                let mut ty = root_ty;
                for (index, part) in path.iter().enumerate() {
                    let corvid_ir::IrPathSeg::Field(name) = part else { unreachable!() };
                    let (offset, field) = super::expr::record_field(runtime, ty, name, *span)?;
                    if index + 1 < path.len() {
                        record = builder.ins().load(I64, MemFlags::trusted(), record, offset);
                        ty = &field.ty;
                        continue;
                    }
                    let layout = cl_type_for(&field.ty, *span)?;
                    if let Some(op) = op {
                        let old = builder.ins().load(layout, MemFlags::trusted(), record, offset);
                        hold_next(true);
                        rhs = lower_binop_strict(builder, *op, old, rhs, *span, module, runtime)?;
                        hold_next(false);
                    } else if field.ty == Type::Float && value.ty == Type::Int {
                        rhs = builder.ins().fcvt_from_sint(F64, rhs);
                    }
                    // The assigned value holds the field's refinement (B09).
                    if let Type::Struct(id) = ty {
                        let owner = runtime.ir_types.get(id).map(|t| t.name.as_str()).unwrap_or_default();
                        super::expr::hold_refinement(builder, module, runtime, owner, field, rhs, tested, *span)?;
                    }
                    if is_refcounted_type(&field.ty) {
                        let old = builder.ins().load(I64, MemFlags::trusted(), record, offset);
                        builder.ins().store(MemFlags::trusted(), rhs, record, offset);
                        emit_release(builder, module, runtime, old);
                    } else {
                        builder.ins().store(MemFlags::trusted(), rhs, record, offset);
                    }
                }
                Ok(BlockOutcome::Normal)
            }
        IrStmt::Assign { span, .. } => Err(CodegenError::not_supported(
            "place assignment (x.field = v / xs[i] = v / compound ops) runs on the interpreter only",
            *span,
        )),
        IrStmt::Return { value, status, span } => {
            // Only a page handler's own body sends a refusal; a return the
            // compiler moved into a function of its own would lose it.
            if status.is_some() && !runtime.returns_page_status.get() {
                return Err(CodegenError::not_supported(
                    "a refusal page returned from inside a block the compiler runs as a function of its own; return the page with its status from the route's body",
                    *span,
                ));
            }
            let v = match value {
                Some(e) => lower_expr(
                    builder,
                    e,
                    current_return_ty,
                    env,
                    func_ids_by_def,
                    module,
                    runtime,
                )?,
                None => {
                    if matches!(current_return_ty, Type::Nothing) {
                        emit_function_return_void(builder, module, runtime);
                        return Ok(BlockOutcome::Terminated);
                    }
                    return Err(CodegenError::not_supported(
                        "bare `return` in non-`Nothing` function",
                        *span,
                    ));
                }
            };
            // The return value is an Owned temp (per the three-state
            // ownership model — every `lower_expr` returns Owned for
            // refcounted types). The caller will receive the +1 we
            // hold; nothing more to do for the value itself.
            //
            // Release every refcounted local across all live scopes
            // before transferring control. Walk innermost-first to
            // mirror lexical scope exit order (matters only if the
            // `release` call has side effects we care about, which it
            // doesn't, but the ordering is conventional).
            emit_page_return(builder, v, *status, module, runtime);
            Ok(BlockOutcome::Terminated)
        }
        IrStmt::Expr { expr, .. } => {
            let v = lower_expr(
                builder,
                expr,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            )?;
            // Discarded statement-expression:
            //   - If the expression is a BARE Local read, the value
            //     belongs to the Local binding; the .6d pass handles
            //     its lifetime via block-exit drops or last-use kills.
            //     Under flag-off the pre-.6d path retained at read
            //     time, so we release to match.
            //   - If the expression is anything else (call, composite,
            //     literal), it produced a fresh Owned temp with no
            //     owner — always release, regardless of flag, since
            //     the pass has no Local to drop.
            if is_refcounted_type(&expr.ty) {
                let is_bare_local = matches!(&expr.kind, IrExprKind::Local { .. });
                if !is_bare_local {
                    emit_release(builder, module, runtime, v);
                }
            }
            Ok(BlockOutcome::Normal)
        }
        IrStmt::Let {
            local_id,
            ty,
            value,
            span,
            ..
        } => {
            let cl_ty = cl_type_for(ty, *span)?;
            let refcounted = is_refcounted_type(ty);
            // Declare-or-reuse: a fresh `LocalId` gets a new Cranelift
            // `Variable`; reassignment to a name already bound in this
            // function reuses the existing Variable. A rebinding to a
            // value held differently was given a local of its own before
            // this (`retyped_locals`), so a type change here is a bug in
            // that pass: a clean `CodegenError`, never a Cranelift panic.
            let (var, is_reassignment) = match env.get(local_id) {
                Some(&(existing_var, existing_ty)) => {
                    if existing_ty != cl_ty {
                        return Err(CodegenError::cranelift(
                            format!(
                                "variable redeclared with different type: was {existing_ty}, now {cl_ty} — typechecker should have caught this"
                            ),
                            *span,
                        ));
                    }
                    (existing_var, true)
                }
                None => {
                    let new_var = runtime.declare_variable(builder, cl_ty);
                    env.insert(*local_id, (new_var, cl_ty));
                    (new_var, false)
                }
            };
            // Reassignment of a refcounted local: the old value's +1
            // drops here, after the new value (which came pre-Owned
            // from `lower_expr`) is computed, because in
            // `text = text + "t"` or `text = text.trim()` the new value
            // reads the old one. Both ownership paths do this. The
            // unified pass's analysis models it: a rebinding `Let`
            // reads the old value as its last, consuming use
            // (`dataflow::cfg`), so the pass never drops that value
            // itself.
            let old = (refcounted && is_reassignment).then(|| builder.use_var(var));
            let v = lower_expr(
                builder,
                value,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            )?;
            if let Some(old) = old {
                emit_release(builder, module, runtime, old);
            }
            // The Value flowing into a refcounted
            // binding must be stack-map-declared so Cranelift spills
            // it across safepoints. Cranelift's safepoint pass
            // tracks liveness through SSA phis for Values that
            // travel between blocks via the Variable facade, but
            // only for Values originally declared here.
            if refcounted {
                builder.declare_value_needs_stack_map(v);
            }
            builder.def_var(var, v);
            Ok(BlockOutcome::Normal)
        }
        IrStmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => lower_if(
            builder,
            cond,
            then_block,
            else_block.as_ref(),
            current_return_ty,
            env,
            loop_stack,
            func_ids_by_def,
            module,
            runtime,
        ),
        IrStmt::For {
            var_local,
            iter,
            body,
            walks_its_own_copy,
            span,
            ..
        } => lower_for(
            builder,
            *var_local,
            iter,
            body,
            *walks_its_own_copy,
            *span,
            runtime.rules.counting.get().counts_passes_of(stmt),
            current_return_ty,
            env,
            loop_stack,
            func_ids_by_def,
            module,
            runtime,
        ),
        IrStmt::Destructure { span, .. } => Err(CodegenError::not_supported(
            "destructuring runs on the interpreter only",
            *span,
        )),
        IrStmt::Parallel { arms, span } => {
            super::parallel::lower_parallel(builder, arms, *span, env, func_ids_by_def, module, runtime)?;
            Ok(BlockOutcome::Normal)
        }
        IrStmt::Atomic { database, body, span } => lower_atomic(
            builder, database.as_ref(), body, *span, current_return_ty, env, loop_stack, func_ids_by_def, module, runtime,
        ),
        IrStmt::While { cond, body, span } => lower_while(
            builder,
            cond,
            body,
            *span,
            runtime.rules.counting.get().counts_passes_of(stmt),
            current_return_ty,
            env,
            loop_stack,
            func_ids_by_def,
            module,
            runtime,
        ),
        IrStmt::Approve { label, args, by, span } => {
            // Lower approve args once, keep their side effects, and
            // forward the typed values into the native runtime so the
            // trace matches interpreter ApprovalRequest args.
            let approve_arg_vals = args
                .iter()
                .map(|a| {
                    lower_expr(
                        builder,
                        a,
                        current_return_ty,
                        env,
                        func_ids_by_def,
                        module,
                        runtime,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            // An approval is shown a grounded number as its number, read
            // from the heap value without a reference: an approval borrows
            // its arguments (grounded methods GM-4c-3).
            let approve_arg_tys = args
                .iter()
                .map(|a| if crate::grounded_scalar(&a.ty) { super::expr::ungrounded(&a.ty).clone() } else { a.ty.clone() })
                .collect::<Vec<_>>();
            let shown_arg_vals = approve_arg_vals
                .iter()
                .zip(args.iter())
                .map(|(value, arg)| {
                    if crate::grounded_scalar(&arg.ty) {
                        super::expr::read_grounded_number(builder, *value, super::expr::ungrounded(&arg.ty))
                    } else {
                        *value
                    }
                })
                .collect::<Vec<_>>();
            let label_val = emit_string_const(builder, module, runtime, label, *span)?;
            let trace_payload = recorded_values_payload(
                builder,
                module,
                runtime,
                &shown_arg_vals,
                &approve_arg_tys,
                *span,
            )?;
            // The role that decides the step (`approve X(...) by "role"`),
            // or the empty string, which names none.
            let by_val = emit_string_const(builder, module, runtime, by.as_deref().unwrap_or(""), *span)?;
            let place = crate::lowering::runtime_call::emit_stop_place(builder, module, runtime, *span)?;
            let approve_fref = module.declare_func_in_func(runtime.approve_sync, builder.func);
            let call = builder.ins().call(
                approve_fref,
                &[
                    label_val,
                    trace_payload.type_tags,
                    trace_payload.count,
                    trace_payload.values_ptr,
                    by_val,
                    place,
                ],
            );
            let results: Vec<ClValue> = builder.inst_results(call).iter().copied().collect();
            emit_release(builder, module, runtime, label_val);
            emit_release(builder, module, runtime, by_val);
            emit_release(builder, module, runtime, trace_payload.type_tags);
            for owned in trace_payload.owned_values {
                emit_release(builder, module, runtime, owned);
            }

            // In a library the runtime holds a refusal, and the test the
            // expansion put after this statement unwinds to the host, which
            // reads it as the call's status (library failures LF-1). In a
            // binary the runtime has ended the program on a refusal; a held
            // request's run that stops at a step nobody granted is the one
            // that comes back, having said so to the server, and ends here.
            if !runtime.outage_plan.holds() {
                let denied = builder.ins().icmp_imm(IntCC::Equal, results[0], 0);
                let deny_block = builder.create_block();
                let continue_block = builder.create_block();
                builder
                    .ins()
                    .brif(denied, deny_block, &[], continue_block, &[]);

                builder.switch_to_block(deny_block);
                builder.seal_block(deny_block);
                builder
                    .ins()
                    .trap(cranelift_codegen::ir::TrapCode::unwrap_user(1));

                builder.switch_to_block(continue_block);
                builder.seal_block(continue_block);
            }
            Ok(BlockOutcome::Normal)
        }
        IrStmt::Pass { .. } => Ok(BlockOutcome::Normal),
        IrStmt::Break { span } => lower_break_or_continue(
            builder,
            true,
            *span,
            loop_stack,
            module,
            runtime,
        ),
        IrStmt::Continue { span } => lower_break_or_continue(
            builder,
            false,
            *span,
            loop_stack,
            module,
            runtime,
        ),
        // Dup/Drop as first-class IR operations. In the fallback
        // path the ownership analysis pass hasn't been
        // written yet, so these variants never appear in the IR
        // codegen receives (only `None` borrow_sigs and no
        // Dup/Drop statements — all ownership is still handled by
        // the scattered `emit_retain`/`emit_release` calls in the
        // expression lowerings). 17b-1b replaces that with the
        // analysis pass that actually emits these. For forward
        // compatibility the handlers are present and correct today:
        // each lowers to a single runtime call on the variable's
        // current value, with a type-based no-op for non-refcounted
        // locals.
        IrStmt::Dup { local_id, span } => {
            let (var, cl_ty) = *env.get(local_id).ok_or_else(|| {
                CodegenError::cranelift(
                    format!("Dup references unknown local {:?}", local_id),
                    *span,
                )
            })?;
            // Non-refcounted locals use I64/F64/I8 for primitives;
            // only I64 values that point at refcounted payloads need
            // retain. The analysis pass is responsible for only
            // emitting Dup on refcounted locals — if a non-I64
            // slipped through, that's a bug in the analysis, not
            // a silent no-op here.
            if cl_ty != I64 {
                return Err(CodegenError::cranelift(
                    format!(
                        "Dup on non-I64 local (cl_ty={cl_ty:?}) — analysis \
                         should have filtered this out"
                    ),
                    *span,
                ));
            }
            let v = builder.use_var(var);
            emit_retain(builder, module, runtime, v);
            Ok(BlockOutcome::Normal)
        }
        IrStmt::Drop { local_id, span } => {
            let (var, cl_ty) = *env.get(local_id).ok_or_else(|| {
                CodegenError::cranelift(
                    format!("Drop references unknown local {:?}", local_id),
                    *span,
                )
            })?;
            if cl_ty != I64 {
                return Err(CodegenError::cranelift(
                    format!(
                        "Drop on non-I64 local (cl_ty={cl_ty:?}) — analysis \
                         should have filtered this out"
                    ),
                    *span,
                ));
            }
            let v = builder.use_var(var);
            emit_release(builder, module, runtime, v);
            Ok(BlockOutcome::Normal)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_for(
    builder: &mut FunctionBuilder,
    var_local: LocalId,
    iter: &IrExpr,
    body: &IrBlock,
    // The list is a copy made for this loop alone (`IrStmt::For`).
    walks_its_own_copy: bool,
    span: Span,
    // Whether each pass is a round of a calc rule's budget (`rule_rounds`).
    passes_are_rounds: bool,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    // `for n in range(start, end)` counts, holding no list, as the
    // interpreter counts it (`corvid_ir::counted_range`).
    if let Some((start, end)) = corvid_ir::counted_range(iter) {
        return lower_counted_for(
            builder, var_local, start, end, body, passes_are_rounds, current_return_ty, env, loop_stack, func_ids_by_def, module, runtime,
        );
    }
    // An untrusted list is a list at run time: taint is a compile-time
    // mark, and the checker has given the loop variable its untrusted
    // type. The loop is lowered on the plain type.
    let plain_iter;
    let iter = if matches!(iter.ty, Type::Tainted(_)) {
        plain_iter = IrExpr { kind: iter.kind.clone(), ty: iter.ty.untainted().clone(), span: iter.span };
        &plain_iter
    } else {
        iter
    };
    // A grounded list or text is walked as the value inside it, and each
    // item is given its sources, as a field read gives a field its
    // record's. The value is lowered as the grounded value it is, so what
    // produced it attaches its sources as usual.
    let grounded_iter = iter;
    let walked_iter;
    let iter = if let Type::Grounded(inner) = &iter.ty {
        walked_iter = IrExpr { kind: iter.kind.clone(), ty: (**inner).clone(), span: iter.span };
        &walked_iter
    } else {
        iter
    };
    let grounds_items = matches!(grounded_iter.ty, Type::Grounded(_));
    let string_iter = matches!(&iter.ty, Type::String);
    // A stream (native streamed prompts NS-2, NS-4): the loop asks the
    // runtime for each item, a new value the loop variable owns.
    let stream_iter = crate::native_stream_type(&iter.ty);
    let uses_item = block_mentions_local(body, var_local);
    let string_iter_needs_manual_cleanup = string_iter && !uses_item;
    let elem_ty = match &iter.ty {
        Type::List(elem) => (**elem).clone(),
        Type::String => Type::String,
        Type::Stream(item) if stream_iter => (**item).clone(),
        other => {
            return Err(CodegenError::cranelift(
                format!(
                    "`for` iterator has non-list/string type `{other:?}` - typecheck should have caught this"
                ),
                span,
            ));
        }
    };
    // An item that is already grounded keeps its own sources.
    let grounds_items = grounds_items && !matches!(elem_ty, Type::Grounded(_));
    let slot_ty = elem_ty;
    let slot_cl_ty = cl_type_for(&slot_ty, span)?;
    let elem_ty = if grounds_items { Type::Grounded(Box::new(slot_ty.clone())) } else { slot_ty.clone() };
    let elem_cl_ty = cl_type_for(&elem_ty, span)?;
    let elem_refcounted = is_refcounted_type(&elem_ty);
    // A grounded number is a new value with its own reference; any other
    // item is the list's, which the loop takes a reference to.
    let fresh_item = (grounds_items && crate::grounded_scalar(&elem_ty)) || stream_iter;

    let iter_ptr = lower_expr(
        builder,
        grounded_iter,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;

    // Literals, map snapshots and a copy made for the loop are already
    // private to this iteration.
    let fresh_list = walks_its_own_copy || matches!(&iter.kind, IrExprKind::List { .. } | IrExprKind::BuiltinMethod {
        kind: corvid_types::BuiltinMethodKind::MapKeys | corvid_types::BuiltinMethodKind::MapValues, ..
    });
    let iter_ptr = if matches!(iter.ty, Type::List(_)) && !fresh_list {
        let info = runtime.list_typeinfos.get(&slot_ty)
            .ok_or_else(|| CodegenError::cranelift("missing iterator list typeinfo", span))?;
        let data = module.declare_data_in_func(*info, builder.func);
        let addr = builder.ins().symbol_value(I64, data);
        let snapshot = module.declare_func_in_func(runtime.list_snapshot, builder.func);
        let call = builder.ins().call(snapshot, &[iter_ptr, addr]);
        let copy = builder.inst_results(call)[0];
        // The copy is what the loop reads its items' sources from, so it
        // is given the list's before the list is let go.
        if grounds_items {
            super::expr::give_sources(builder, module, runtime, iter_ptr, copy, &iter.ty)?;
        }
        emit_release(builder, module, runtime, iter_ptr);
        copy
    } else {
        iter_ptr
    };
    let length = match &iter.ty {
        Type::List(_) => {
            builder
                .ins()
                .load(I64, cranelift_codegen::ir::MemFlags::trusted(), iter_ptr, 0)
        }
        Type::String => {
            let fref = module.declare_func_in_func(runtime.string_char_len, builder.func);
            let call = builder.ins().call(fref, &[iter_ptr]);
            builder.inst_results(call)[0]
        }
        // A stream has no length: its header asks for the next item.
        Type::Stream(_) => builder.ins().iconst(I64, 0),
        _ => unreachable!("validated above"),
    };
    let stream_item_slot = stream_iter
        .then(|| builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8, 3)));

    let loop_var = runtime.declare_variable(builder, elem_cl_ty);
    let zero_elem = if elem_cl_ty == F64 {
        builder.ins().f64const(0.0)
    } else {
        builder.ins().iconst(elem_cl_ty, 0)
    };
    builder.def_var(loop_var, zero_elem);
    env.insert(var_local, (loop_var, elem_cl_ty));

    let i_var = runtime.declare_variable(builder, I64);
    let zero_i = builder.ins().iconst(I64, 0);
    builder.def_var(i_var, zero_i);

    let header_b = builder.create_block();
    let body_b = builder.create_block();
    let step_b = builder.create_block();
    let exit_b = builder.create_block();

    loop_stack.push(LoopCtx {
        step_block: step_b,
        exit_block: exit_b,
        loop_owned_local: string_iter_needs_manual_cleanup.then_some(loop_var),
    });

    builder.ins().jump(header_b, &[]);

    builder.switch_to_block(header_b);
    let i_now = builder.use_var(i_var);
    let keep_going = match stream_item_slot {
        Some(slot) => {
            let next = module.declare_func_in_func(runtime.stream_next, builder.func);
            let item = builder.ins().stack_addr(I64, slot, 0);
            let call = builder.ins().call(next, &[iter_ptr, item]);
            let got = builder.inst_results(call)[0];
            // A stream's failure is tested by the body's first statement,
            // which the ownership pass's expansion places; without that
            // pass nothing tests it, so the program stops here.
            builder.ins().icmp_imm(IntCC::NotEqual, got, 0)
        }
        None => builder.ins().icmp(IntCC::SignedLessThan, i_now, length),
    };
    builder.ins().brif(keep_going, body_b, &[], exit_b, &[]);

    builder.switch_to_block(body_b);
    builder.seal_block(body_b);
    if passes_are_rounds {
        super::rule_rounds::emit_round(builder, module, runtime);
    }
    let elem_val = match &iter.ty {
        Type::List(_) => {
            let offset = builder.ins().imul_imm(i_now, 8);
            let base = builder.ins().load(I64, MemFlags::trusted(), iter_ptr, 8);
            let elem_addr = builder.ins().iadd(base, offset);
            builder.ins().load(
                slot_cl_ty,
                cranelift_codegen::ir::MemFlags::trusted(),
                elem_addr,
                0,
            )
        }
        Type::String => {
            let fref = module.declare_func_in_func(runtime.string_char_at, builder.func);
            let call = builder.ins().call(fref, &[iter_ptr, i_now]);
            builder.inst_results(call)[0]
        }
        Type::Stream(_) => {
            // The runtime writes an item as 64 bits, as a prompt's reply.
            let bits = builder.ins().stack_load(I64, stream_item_slot.expect("a stream loop has its item slot"), 0);
            match slot_cl_ty {
                I8 => builder.ins().ireduce(I8, bits),
                F64 => builder.ins().bitcast(F64, MemFlags::new(), bits),
                _ => bits,
            }
        }
        _ => unreachable!("validated above"),
    };
    // An item nothing reads is given no sources: a grounded number would
    // be made only to be dropped.
    let elem_val = if grounds_items && uses_item {
        super::expr::give_sources(builder, module, runtime, iter_ptr, elem_val, &slot_ty)?
    } else {
        elem_val
    };
    let elem_refcounted = elem_refcounted && (uses_item || !fresh_item);
    if elem_refcounted {
        builder.declare_value_needs_stack_map(elem_val);
    }
    // A loop binding consumes its own reference. The list still owns the slot.
    if elem_refcounted && !string_iter {
        if uses_item {
            if !fresh_item {
                emit_retain(builder, module, runtime, elem_val);
            }
            builder.def_var(loop_var, elem_val);
        }
    } else if fresh_item && !uses_item {
        // The variable keeps its zero: no grounded number was made. A
        // stream's item was made, and nothing else holds it.
        if stream_iter && is_refcounted_type(&elem_ty) {
            emit_release(builder, module, runtime, elem_val);
        }
    } else {
        builder.def_var(loop_var, elem_val);
    }

    let outer_temporaries = runtime.return_temporaries.borrow().len();
    runtime.return_temporaries.borrow_mut().push(iter_ptr);
    if string_iter_needs_manual_cleanup {
        runtime.return_temporaries.borrow_mut().push(elem_val);
    }
    let body_outcome = lower_block(
        builder,
        body,
        current_return_ty,
        env,
        loop_stack,
        func_ids_by_def,
        module,
        runtime,
    );
    runtime.return_temporaries.borrow_mut().truncate(outer_temporaries);
    match body_outcome? {
        BlockOutcome::Normal => {
            if string_iter_needs_manual_cleanup {
                let current = builder.use_var(loop_var);
                emit_release(builder, module, runtime, current);
            }
            builder.ins().jump(step_b, &[]);
        }
        BlockOutcome::Terminated => {
        }
    }

    builder.switch_to_block(step_b);
    builder.seal_block(step_b);
    let i_next = builder.ins().iadd_imm(i_now, 1);
    builder.def_var(i_var, i_next);
    builder.ins().jump(header_b, &[]);

    builder.seal_block(header_b);

    builder.switch_to_block(exit_b);
    builder.seal_block(exit_b);
    loop_stack.pop();

    emit_release(builder, module, runtime, iter_ptr);
    Ok(BlockOutcome::Normal)
}

/// Lower `for n in range(start, end)` as a count: `n` takes each whole
/// number from `start` up to, not including, `end`, with no list made, so
/// the loop runs over any range an `Int` allows. `start` is evaluated
/// before `end`, as the call evaluates them. `n` never passes `end`, so
/// the step cannot overflow.
#[allow(clippy::too_many_arguments)]
fn lower_counted_for(
    builder: &mut FunctionBuilder,
    var_local: LocalId,
    start: &IrExpr,
    end: &IrExpr,
    body: &IrBlock,
    passes_are_rounds: bool,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    let start = lower_expr(builder, start, current_return_ty, env, func_ids_by_def, module, runtime)?;
    let end = lower_expr(builder, end, current_return_ty, env, func_ids_by_def, module, runtime)?;
    let loop_var = runtime.declare_variable(builder, I64);
    builder.def_var(loop_var, start);
    env.insert(var_local, (loop_var, I64));
    // The count is its own variable: the body may assign to `n`, and the
    // next pass still takes the next number.
    let count = runtime.declare_variable(builder, I64);
    builder.def_var(count, start);

    let header_b = builder.create_block();
    let body_b = builder.create_block();
    let step_b = builder.create_block();
    let exit_b = builder.create_block();
    loop_stack.push(LoopCtx { step_block: step_b, exit_block: exit_b, loop_owned_local: None });
    builder.ins().jump(header_b, &[]);

    builder.switch_to_block(header_b);
    let now = builder.use_var(count);
    let keep_going = builder.ins().icmp(IntCC::SignedLessThan, now, end);
    builder.ins().brif(keep_going, body_b, &[], exit_b, &[]);

    builder.switch_to_block(body_b);
    builder.seal_block(body_b);
    if passes_are_rounds {
        super::rule_rounds::emit_round(builder, module, runtime);
    }
    builder.def_var(loop_var, now);
    match lower_block(builder, body, current_return_ty, env, loop_stack, func_ids_by_def, module, runtime)? {
        BlockOutcome::Normal => {
            builder.ins().jump(step_b, &[]);
        }
        BlockOutcome::Terminated => {}
    }

    builder.switch_to_block(step_b);
    builder.seal_block(step_b);
    let next = builder.ins().iadd_imm(now, 1);
    builder.def_var(count, next);
    builder.ins().jump(header_b, &[]);
    builder.seal_block(header_b);

    builder.switch_to_block(exit_b);
    builder.seal_block(exit_b);
    loop_stack.pop();
    Ok(BlockOutcome::Normal)
}

/// Lower `while cond: body` (slice 45k). Simpler than `for`: the
/// header re-evaluates the condition before every iteration, and
/// `continue` jumps back to the header (there is no step block).
#[allow(clippy::too_many_arguments)]
fn lower_while(
    builder: &mut FunctionBuilder,
    cond: &IrExpr,
    body: &IrBlock,
    _span: Span,
    // Whether each pass is a round of a calc rule's budget (`rule_rounds`).
    passes_are_rounds: bool,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    let header_b = builder.create_block();
    let body_b = builder.create_block();
    let exit_b = builder.create_block();

    loop_stack.push(LoopCtx {
        // `continue` re-checks the condition — the header IS the
        // step block for a while loop.
        step_block: header_b,
        exit_block: exit_b,
        loop_owned_local: None,
    });

    builder.ins().jump(header_b, &[]);

    builder.switch_to_block(header_b);
    // Condition lowering may span multiple CLIF blocks (e.g. short-
    // circuit `and`/`or`), so the brif is emitted from wherever it
    // ends; the backedge always re-enters `header_b`.
    let cond_val = lower_expr(
        builder,
        cond,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;
    builder.ins().brif(cond_val, body_b, &[], exit_b, &[]);

    builder.switch_to_block(body_b);
    builder.seal_block(body_b);
    if passes_are_rounds {
        super::rule_rounds::emit_round(builder, module, runtime);
    }
    let body_outcome = lower_block(
        builder,
        body,
        current_return_ty,
        env,
        loop_stack,
        func_ids_by_def,
        module,
        runtime,
    )?;
    match body_outcome {
        BlockOutcome::Normal => {
            builder.ins().jump(header_b, &[]);
        }
        BlockOutcome::Terminated => {
        }
    }
    builder.seal_block(header_b);

    builder.switch_to_block(exit_b);
    builder.seal_block(exit_b);
    loop_stack.pop();
    Ok(BlockOutcome::Normal)
}

/// Release refcounted locals deeper than `floor_depth`, then jump to
/// the given block. Shared by `break` and `continue`.
fn lower_break_or_continue(
    builder: &mut FunctionBuilder,
    is_break: bool,
    span: Span,
    loop_stack: &mut Vec<LoopCtx>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    let ctx = loop_stack.last().ok_or_else(|| {
        CodegenError::cranelift(
            format!(
                "`{}` outside of a loop — typecheck or parser should have caught this",
                if is_break { "break" } else { "continue" }
            ),
            span,
        )
    })?;
    // The ownership pass drops the body's locals itself; only a loop
    // variable the pass does not see is released here.
    if let Some(loop_var) = ctx.loop_owned_local {
        let current = builder.use_var(loop_var);
        emit_release(builder, module, runtime, current);
    }
    let target = if is_break {
        ctx.exit_block
    } else {
        ctx.step_block
    };
    builder.ins().jump(target, &[]);
    Ok(BlockOutcome::Terminated)
}

fn block_mentions_local(block: &IrBlock, target: LocalId) -> bool {
    block
        .stmts
        .iter()
        .any(|stmt| stmt_mentions_local(stmt, target))
}

fn stmt_mentions_local(stmt: &IrStmt, target: LocalId) -> bool {
    match stmt {
        IrStmt::Let { value, .. }
        | IrStmt::Expr { expr: value, .. }
        | IrStmt::Yield { value, .. } => expr_mentions_local(value, target),
        IrStmt::Assign {
            local_id,
            path,
            value,
            ..
        } => {
            *local_id == target
                || path.iter().any(|seg| match seg {
                    corvid_ir::IrPathSeg::Index(idx) => expr_mentions_local(idx, target),
                    corvid_ir::IrPathSeg::Field(_) => false,
                })
                || expr_mentions_local(value, target)
        }
        IrStmt::Return { value, .. } => value
            .as_ref()
            .is_some_and(|value| expr_mentions_local(value, target)),
        IrStmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            expr_mentions_local(cond, target)
                || block_mentions_local(then_block, target)
                || else_block
                    .as_ref()
                    .is_some_and(|else_block| block_mentions_local(else_block, target))
        }
        IrStmt::For { iter, body, .. } => {
            expr_mentions_local(iter, target) || block_mentions_local(body, target)
        }
        IrStmt::While { cond, body, .. } => {
            expr_mentions_local(cond, target) || block_mentions_local(body, target)
        }
        IrStmt::Atomic { body, .. } => block_mentions_local(body, target),
        IrStmt::Destructure { value, .. } => expr_mentions_local(value, target),
        IrStmt::Parallel { arms, .. } => {
            arms.iter().any(|arm| expr_mentions_local(&arm.call, target))
        }
        IrStmt::Approve { args, .. } => args.iter().any(|arg| expr_mentions_local(arg, target)),
        IrStmt::Break { .. }
        | IrStmt::Continue { .. }
        | IrStmt::Pass { .. }
        | IrStmt::Dup { .. }
        | IrStmt::Drop { .. } => false,
    }
}

fn expr_mentions_local(expr: &IrExpr, target: LocalId) -> bool {
    match &expr.kind {
        IrExprKind::MapLiteral { keys, values } => keys
            .iter()
            .chain(values)
            .any(|e| expr_mentions_local(e, target)),
        IrExprKind::Match { scrutinee, arms } => {
            expr_mentions_local(scrutinee, target)
                || arms.iter().any(|arm| {
                    arm.guard
                        .as_ref()
                        .is_some_and(|g| expr_mentions_local(g, target))
                        || expr_mentions_local(&arm.body, target)
                })
        }
        IrExprKind::ParallelFor { iterable, limit, body, .. } => [iterable, limit, body].into_iter().any(|part| expr_mentions_local(part, target)),
        IrExprKind::Lambda { body, .. } => expr_mentions_local(body, target),
        IrExprKind::StructLiteral { fields, spread, .. } => {
            fields.iter().any(|(_, v)| expr_mentions_local(v, target))
                || spread.as_ref().is_some_and(|s| expr_mentions_local(s, target))
        }
        IrExprKind::PageNew { items, next_cursor } => {
            expr_mentions_local(items, target) || expr_mentions_local(next_cursor, target)
        }
        IrExprKind::TableOp { args, .. } => args.iter().any(|arg| expr_mentions_local(arg, target)),
        IrExprKind::TableQuery { filter, nearest, take, .. } => corvid_ir::table_query_operands(filter, nearest, take).into_iter().any(|e| expr_mentions_local(e, target)),
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            expr_mentions_local(receiver, target)
                || args.iter().any(|a| expr_mentions_local(a, target))
        }
        IrExprKind::Local { local_id, .. } => *local_id == target,
        IrExprKind::Call { kind, args, .. } => {
            matches!(kind, corvid_ir::IrCallKind::ClosureLocal { local_id, .. } if *local_id == target)
                || args.iter().any(|arg| expr_mentions_local(arg, target))
        }
        IrExprKind::FieldAccess { target: inner, .. }
        | IrExprKind::UnwrapGrounded { value: inner }
        | IrExprKind::WeakNew { strong: inner }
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
        | IrExprKind::TryPropagate { inner }
        | IrExprKind::TrustBoundary { inner }
        | IrExprKind::Outage(corvid_ir::IrOutage::Checked(inner) | corvid_ir::IrOutage::PendingFor(inner))
        | IrExprKind::TryRetry { body: inner, .. }
        | IrExprKind::UnOp { operand: inner, .. }
        | IrExprKind::WrappingUnOp { operand: inner, .. } => expr_mentions_local(inner, target),
        IrExprKind::Index {
            target: inner,
            index,
        }
        | IrExprKind::BinOp {
            left: inner,
            right: index,
            ..
        }
        | IrExprKind::WrappingBinOp {
            left: inner,
            right: index,
            ..
        } => expr_mentions_local(inner, target) || expr_mentions_local(index, target),
        IrExprKind::List { items } => items.iter().any(|item| expr_mentions_local(item, target)),
        IrExprKind::Replay {
            trace,
            arms,
            else_body,
        } => {
            expr_mentions_local(trace, target)
                || arms
                    .iter()
                    .any(|arm| expr_mentions_local(&arm.body, target))
                || expr_mentions_local(else_body, target)
        }
        IrExprKind::Literal(_) | IrExprKind::Decl { .. } | IrExprKind::OptionNone | IrExprKind::Outage(corvid_ir::IrOutage::Pending | corvid_ir::IrOutage::Clear { .. } | corvid_ir::IrOutage::Unwind | corvid_ir::IrOutage::DeadlineBegin(_) | corvid_ir::IrOutage::DeadlineEnd | corvid_ir::IrOutage::DeadlineDepth | corvid_ir::IrOutage::Failure) => false,
    }
}

/// bodies; both, if they fall through, `jump` to a merge block. If
/// neither falls through, merge is terminated with a trap (dead code)
/// and the enclosing `lower_block` is told the statement terminated.
fn lower_if(
    builder: &mut FunctionBuilder,
    cond: &IrExpr,
    then_block_ir: &IrBlock,
    else_block_ir: Option<&IrBlock>,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    let cond_val = lower_expr(
        builder,
        cond,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;

    let then_b = builder.create_block();
    let else_b = if else_block_ir.is_some() {
        Some(builder.create_block())
    } else {
        None
    };
    let merge_b = builder.create_block();
    let false_target = else_b.unwrap_or(merge_b);
    builder.ins().brif(cond_val, then_b, &[], false_target, &[]);

    // `any_fell_through` starts true when there's no else because the
    // cond-false path flows straight to merge via the brif above.
    let mut any_fell_through = else_b.is_none();

    // Then branch — push a new scope for branch-local refcounted Lets;
    // pop after lowering, releasing each local's refcount if the
    // branch fell through normally.
    builder.switch_to_block(then_b);
    builder.seal_block(then_b);
    let then_outcome = lower_block(
        builder,
        then_block_ir,
        current_return_ty,
        env,
        loop_stack,
        func_ids_by_def,
        module,
        runtime,
    )?;
    if matches!(then_outcome, BlockOutcome::Normal) {
        // The ownership pass already dropped this branch's locals.
        builder.ins().jump(merge_b, &[]);
        any_fell_through = true;
    } else {
    }

    // Else branch (if present).
    if let (Some(else_b), Some(else_body)) = (else_b, else_block_ir) {
        builder.switch_to_block(else_b);
        builder.seal_block(else_b);
        let else_outcome = lower_block(
            builder,
            else_body,
            current_return_ty,
            env,
            loop_stack,
            func_ids_by_def,
            module,
            runtime,
        )?;
        if matches!(else_outcome, BlockOutcome::Normal) {
            builder.ins().jump(merge_b, &[]);
            any_fell_through = true;
        } else {
        }
    }

    builder.switch_to_block(merge_b);
    builder.seal_block(merge_b);
    if !any_fell_through {
        // Nothing flows here — both branches returned. Terminate the
        // unreachable merge with a trap so Cranelift's verifier is
        // satisfied, and tell the enclosing block the statement
        // terminated.
        builder
            .ins()
            .trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
        return Ok(BlockOutcome::Terminated);
    }
    Ok(BlockOutcome::Normal)
}

/// `atomic:`: the body's table writes commit together when it reaches its
/// end, and a `?` that leaves it undoes them (`roll_back_open_block`), as
/// on the interpreter (`Interpreter::eval_atomic`). The runtime begins,
/// commits and rolls back through the same functions the interpreter
/// calls, so the trace is the same. A body that touches no table has
/// nothing to commit and runs as a plain block.
#[allow(clippy::too_many_arguments)]
fn lower_atomic(
    builder: &mut FunctionBuilder,
    database: Option<&corvid_ir::IrDatabase>,
    body: &IrBlock,
    span: Span,
    current_return_ty: &Type,
    env: &mut HashMap<LocalId, (Variable, clir::Type)>,
    loop_stack: &mut Vec<LoopCtx>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<BlockOutcome, CodegenError> {
    let Some(database) = database else {
        return lower_block(builder, body, current_return_ty, env, loop_stack, func_ids_by_def, module, runtime);
    };
    let name = lower_string_literal(builder, module, runtime, &database.name, span)?;
    let begin = module.declare_func_in_func(runtime.table_begin, builder.func);
    builder.ins().call(begin, &[name]);
    // A block that could not begin stops the run before its body writes
    // anything outside a transaction, as the interpreter's does.
    let stop = module.declare_func_in_func(runtime.outage_stop_if_pending, builder.func);
    builder.ins().call(stop, &[]);
    let enclosing = runtime.in_atomic_block.replace(true);
    let outcome = lower_block(builder, body, current_return_ty, env, loop_stack, func_ids_by_def, module, runtime);
    runtime.in_atomic_block.set(enclosing);
    let outcome = outcome?;
    if let BlockOutcome::Normal = outcome {
        let commit = module.declare_func_in_func(runtime.table_commit, builder.func);
        builder.ins().call(commit, &[]);
        let stop = module.declare_func_in_func(runtime.outage_stop_if_pending, builder.func);
        builder.ins().call(stop, &[]);
    }
    Ok(outcome)
}

/// [`super::expr::combine_text_scalar_values`] for a step on a list's item
/// or a map's value. When `tested` (a library call, whose statement is
/// tested after it), the runtime may hold the step's failure, a `Decimal`
/// past its digits or a `Duration` divided by zero, for that test to
/// unwind the call; it would otherwise end the process that loaded the
/// library.
#[allow(clippy::too_many_arguments)]
fn combine_held(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    tested: bool,
    op: BinaryOp,
    element: &Type,
    item_ty: &Type,
    old: ClValue,
    item: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    if tested {
        super::expr::set_runtime_may_hold(builder, module, runtime, true);
    }
    let combined = super::expr::combine_text_scalar_values(builder, module, runtime, op, element, item_ty, old, item, span);
    if tested {
        super::expr::set_runtime_may_hold(builder, module, runtime, false);
    }
    combined
}
