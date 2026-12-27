use super::*;

/// How the code behind a function value of type `ty` is called: the value
/// itself first, then each argument in the machine type a named function
/// takes it in, and the result in the type a named function returns it in
/// (none for `Nothing`).
///
/// Who releases what is one rule for every function value
/// (docs/proposals/function-values-in-native-code.md): each counted
/// argument is given, so the code behind the value releases it or passes
/// it on; a counted result is given back; the value itself is lent.
pub(in crate::lowering) fn signature(module: &ObjectModule, ty: &Type, span: Span) -> Result<Signature, CodegenError> {
    let Type::Function { params, ret, .. } = ty else {
        return Err(CodegenError::cranelift("a function value's type is not a function type", span));
    };
    let mut sig = module.make_signature();
    // Slot zero is the closure itself, including for a named function.
    sig.params.push(AbiParam::new(I64));
    for param in params {
        sig.params.push(AbiParam::new(cl_type_for(param, span)?));
    }
    if !matches!(**ret, Type::Nothing) {
        sig.returns.push(AbiParam::new(cl_type_for(ret, span)?));
    }
    Ok(sig)
}

pub(super) fn create(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    functions: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let Type::Function {
        params: types, ret, ..
    } = &expr.ty
    else {
        unreachable!()
    };
    let sig = signature(module, &expr.ty, expr.span)?;
    let func = module
        .declare_anonymous_function(&sig)
        .map_err(|e| CodegenError::cranelift(e.to_string(), expr.span))?;
    // What this value's parameters are called, by its code, as the
    // interpreter's value remembers them: a lambda's as written, a named
    // function's as declared. With them, its source and what it reaches
    // (`corvid_ir::function_identity`) and whether it
    // captures a value, which name it in a durable job as the interpreter
    // names it: a capture is a local the lambda reads and does not bind
    // (`corvid_ir::free_locals`), the rule the interpreter asks too.
    let known = match &expr.kind {
        IrExprKind::Lambda { params, source_hash, .. } => Some(crate::lowering::runtime::FunctionValueName {
            names: params.iter().map(|param| param.name.clone()).collect(),
            source: corvid_ir::function_identity(source_hash.as_deref(), expr, &|id| runtime.agent_reach.get(&id).cloned()),
            captures: !corvid_ir::free_locals(expr).is_empty(),
        }),
        IrExprKind::Decl { def_id, .. } => runtime.agent_function_values.get(def_id).cloned(),
        _ => None,
    };
    if let Some(known) = known {
        runtime.function_value_names.borrow_mut().push((func, known));
    }
    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, func.as_u32()), sig);
    let mut builder_ctx = FunctionBuilderContext::new();
    let mut inner = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
    let entry = inner.create_block();
    inner.append_block_params_for_function_params(entry);
    inner.switch_to_block(entry);
    inner.seal_block(entry);
    let arguments = inner.block_params(entry).to_vec();
    let mut captures = Vec::new();
    let value = match &expr.kind {
        IrExprKind::Decl { def_id, .. } => {
            let id = functions
                .get(def_id)
                .ok_or_else(|| CodegenError::cranelift("missing callback definition", expr.span))?;
            let target = module.declare_func_in_func(*id, inner.func);
            // Calling a named function through a value is a call to it,
            // which nests one deeper in a calc rule, as on the interpreter
            // (`rule_rounds`); its body counts its own round.
            let nests = runtime.rules.counting.get() != crate::rule_rounds::Counting::Not;
            if nests {
                crate::lowering::rule_rounds::emit_call_enter(&mut inner, module, runtime);
            }
            // Each counted argument was given to this function, and is
            // passed on as it came: a named function ends every parameter
            // itself (the ownership pass makes it move each into what it
            // returns or drop it, read or not).
            let call = inner.ins().call(target, &arguments[1..]);
            if nests {
                crate::lowering::rule_rounds::emit_call_leave(&mut inner, module, runtime);
            }
            inner.inst_results(call).first().copied()
        }
        IrExprKind::Lambda { params, body, .. } => {
            // A lambda's body is a round of a calc rule that reaches it,
            // as on the interpreter (`rule_rounds`).
            if runtime.rules.counting.get() != crate::rule_rounds::Counting::Not {
                crate::lowering::rule_rounds::emit_round(&mut inner, module, runtime);
            }
            captures = crate::native_lambda_locals(body).ok_or_else(|| {
                CodegenError::not_supported("this lambda body requires the interpreter", expr.span)
            })?;
            captures.retain(|(id, _)| !params.iter().any(|p| p.local_id == *id));
            let mut locals = HashMap::new();
            // Each counted argument was given to this function. The body
            // takes a reference of its own for every read, so the one
            // given is released when the body is done, or skipped.
            let mut given = Vec::new();
            for ((param, ty), arg) in params.iter().zip(types).zip(&arguments[1..]) {
                let layout = cl_type_for(ty, expr.span)?;
                let var = Variable::from_u32(locals.len() as u32);
                inner.declare_var(var, layout);
                inner.def_var(var, *arg);
                locals.insert(param.local_id, (var, layout));
                if is_refcounted_type(ty) {
                    inner.declare_value_needs_stack_map(*arg);
                    given.push(*arg);
                }
            }
            for (index, (id, ty)) in captures.iter().enumerate() {
                let layout = cl_type_for(ty, expr.span)?;
                let value = inner.ins().load(
                    layout,
                    MemFlags::trusted(),
                    arguments[0],
                    capture_offset(index),
                );
                if is_refcounted_type(ty) {
                    inner.declare_value_needs_stack_map(value);
                }
                let var = Variable::from_u32(locals.len() as u32);
                inner.declare_var(var, layout);
                inner.def_var(var, value);
                locals.insert(*id, (var, layout));
            }
            // A lifted lambda (LF-4b, TE-3f) runs nothing while a failure is
            // held. In a library a failure in an expression is held until
            // the statement's test, and the expression goes on to it, so a
            // call of this lambda later in the same expression must not run
            // its tool or prompt. Its zero answer is never read; the slot is
            // tested after the call.
            if matches!(body.kind, IrExprKind::Outage(corvid_ir::IrOutage::Checked(_))) {
                let flag = module.declare_data_in_func(runtime.outage_flag, inner.func);
                let address = inner.ins().symbol_value(I64, flag);
                let held = inner.ins().load(clir::types::I8, MemFlags::trusted(), address, 0);
                let skip = inner.create_block();
                let run = inner.create_block();
                inner.ins().brif(held, skip, &[], run, &[]);
                inner.switch_to_block(skip);
                inner.seal_block(skip);
                for value in &given {
                    emit_release(&mut inner, module, runtime, *value);
                }
                if matches!(**ret, Type::Nothing) {
                    inner.ins().return_(&[]);
                } else {
                    let zero = match cl_type_for(ret, expr.span)? {
                        F64 => inner.ins().f64const(0.0),
                        other => inner.ins().iconst(other, 0),
                    };
                    inner.ins().return_(&[zero]);
                }
                inner.switch_to_block(run);
                inner.seal_block(run);
            }
            // The ownership pass does not walk a lambda's body, so no
            // read in it has a reference set aside: each read of a held
            // value takes its own, as a read in a `match` arm does. A
            // held list passed to an agent is then the agent's to end,
            // and the lambda still holds its own for the next call.
            let enclosing = runtime.in_match_operand.replace(true);
            let value = lower_expr(
                &mut inner,
                body,
                ret,
                &locals,
                functions,
                module,
                runtime,
            );
            runtime.in_match_operand.set(enclosing);
            let value = value?;
            for value in &given {
                emit_release(&mut inner, module, runtime, *value);
            }
            (!matches!(**ret, Type::Nothing)).then_some(value)
        }
        _ => unreachable!(),
    };
    match value {
        Some(value) => inner.ins().return_(&[value]),
        None => inner.ins().return_(&[]),
    };
    inner.finalize();
    define_function_with_stack_maps(module, func, &mut ctx, runtime, expr.span, "callback")?;

    let info = if captures.iter().any(|(_, ty)| is_refcounted_type(ty)) {
        // The environment has the same slot layout as a record. Its first
        // slot holds code and the remaining slots own the captured values.
        let fields = std::iter::once(Type::Int)
            .chain(captures.iter().map(|(_, ty)| ty.clone()))
            .enumerate()
            .map(|(index, ty)| corvid_ir::IrField {
                name: index.to_string(),
                ty,
                refinement: None,
                label: None,
                json_key: None,
                span: expr.span,
            })
            .collect();
        let layout = corvid_ir::IrType {
            id: DefId(func.as_u32()),
            name: format!("callback.env.{}", func.as_u32()),
            fields,
            variants: Vec::new(),
            span: expr.span,
        };
        let destroy = define_struct_destructor(module, &layout, runtime)?;
        let trace = define_struct_trace(module, &layout, runtime)?;
        emit_struct_typeinfo(module, &layout, Some(destroy), trace, runtime)?
    } else {
        runtime.callback_typeinfo
    };
    let info = module.declare_data_in_func(info, builder.func);
    let info = builder.ins().symbol_value(I64, info);
    let bytes = builder.ins().iconst(I64, 8 * (captures.len() as i64 + 1));
    let alloc = module.declare_func_in_func(runtime.alloc_typed, builder.func);
    let call = builder.ins().call(alloc, &[bytes, info]);
    let handle = builder.inst_results(call)[0];
    let target = module.declare_func_in_func(func, builder.func);
    let address = builder.ins().func_addr(I64, target);
    builder.ins().store(MemFlags::trusted(), address, handle, 0);
    for (index, (id, ty)) in captures.iter().enumerate() {
        let var = env
            .get(id)
            .ok_or_else(|| CodegenError::cranelift("unbound lambda capture", expr.span))?
            .0;
        let value = builder.use_var(var);
        if is_refcounted_type(ty) {
            emit_retain(builder, module, runtime, value);
        }
        builder
            .ins()
            .store(MemFlags::trusted(), value, handle, capture_offset(index));
    }
    Ok(handle)
}

fn capture_offset(index: usize) -> i32 {
    8 * (index as i32 + 1)
}
