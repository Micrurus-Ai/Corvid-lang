//! Constructor lowering for refcounted heap values — struct,
//! result, option, and string-literal sites — plus the
//! grounded-value attestation emission that wraps the bare struct
//! payload with provenance metadata.
//!
//! Each constructor allocates the value as Owned (refcount = 1)
//! and either uses `corvid_alloc_with_destructor` (when the type
//! has refcounted children that need a per-instance destructor) or
//! the bare allocator. Argument values transfer ownership into the
//! container without extra retain/release.

use super::*;

pub fn emit_grounded_value_attestation(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    value: ClValue,
    grounded_ty: &Type,
    source_name: &str,
    confidence: f64,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let source_name_val = emit_string_const(builder, module, runtime, source_name, span)?;
    let confidence_val = builder.ins().f64const(confidence);
    let attest_id = match grounded_ty {
        Type::Grounded(inner) => match inner.as_ref() {
            Type::Int => runtime.grounded_attest_int,
            Type::Bool => runtime.grounded_attest_bool,
            Type::Float => runtime.grounded_attest_float,
            Type::String => runtime.grounded_attest_string,
            other => {
                return Err(CodegenError::not_supported(
                    format!(
                        "grounded return `{}` is not yet supported at the native ABI boundary",
                        runtime.type_name(&other)
                    ),
                    span,
                ))
            }
        },
        _ => unreachable!("grounded attestation requires Grounded<T>"),
    };
    let attest_ref = module.declare_func_in_func(attest_id, builder.func);
    let attest_call = builder
        .ins()
        .call(attest_ref, &[value, source_name_val, confidence_val]);
    let attested = builder.inst_results(attest_call)[0];
    emit_release(builder, module, runtime, source_name_val);
    Ok(attested)
}

/// Lower a struct constructor: allocate, store each field at its
/// offset, return the struct pointer (refcount = 1, Owned). Every
/// argument is evaluated before any field's refinement is checked, as on
/// the interpreter.
///
/// Each constructor argument is lowered as an Owned temp; the store
/// transfers ownership into the struct (no extra retain, no release).
/// If the struct has a per-type destructor (at least one refcounted
/// field), we use `corvid_alloc_with_destructor` so `corvid_release`
/// will release those fields when the struct is eventually freed.
pub fn lower_struct_constructor(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    owner: &str,
    fields: &[corvid_ir::IrField],
    typeinfo: cranelift_module::DataId,
    tag: Option<u32>,
    args: &[IrExpr],
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    span: Span,
) -> Result<ClValue, CodegenError> {
    if args.len() != fields.len() {
        return Err(CodegenError::cranelift("constructor arity differs from its layout", span));
    }
    // A construction the expansion hoisted and tests (library failures
    // LF-3c) may hold a refinement's failure; taken before the arguments
    // are lowered, so a construction among them does not.
    let checked = runtime.outage_checked.replace(false);
    // A later argument may propagate an error before construction is complete.
    let outer_temporaries = runtime.return_temporaries.borrow().len();
    let mut values = Vec::with_capacity(args.len());
    for (arg, field) in args.iter().zip(fields) {
        let value = lower_expr(
            builder, arg, current_return_ty, env, func_ids_by_def, module, runtime,
        )?;
        let value = if field.ty == Type::Float && arg.ty == Type::Int {
            builder.ins().fcvt_from_sint(F64, value)
        } else {
            value
        };
        if is_refcounted_type(&field.ty) {
            builder.declare_value_needs_stack_map(value);
            runtime.return_temporaries.borrow_mut().push(value);
        }
        values.push(value);
    }
    // Every value of a refined field holds its refinement (B09), checked
    // once every argument has its value, in the order the fields are
    // declared, as the interpreter checks them.
    for (field, value) in fields.iter().zip(&values) {
        super::hold_refinement(builder, module, runtime, owner, field, *value, checked, span)?;
    }
    runtime.return_temporaries.borrow_mut().truncate(outer_temporaries);
    let header_slots = usize::from(tag.is_some());
    let size = builder.ins().iconst(I64, struct_payload_bytes(header_slots + fields.len()));
    let data = module.declare_data_in_func(typeinfo, builder.func);
    let info = builder.ins().symbol_value(I64, data);
    let alloc = module.declare_func_in_func(runtime.alloc_typed, builder.func);
    let call = builder.ins().call(alloc, &[size, info]);
    let struct_ptr = builder.inst_results(call)[0];
    builder.declare_value_needs_stack_map(struct_ptr);
    if let Some(tag) = tag {
        let tag = builder.ins().iconst(I64, i64::from(tag));
        builder.ins().store(MemFlags::trusted(), tag, struct_ptr, 0);
    }
    for (i, value) in values.into_iter().enumerate() {
        let offset = ((header_slots + i) as i32) * STRUCT_FIELD_SLOT_BYTES;
        builder.ins().store(
            cranelift_codegen::ir::MemFlags::trusted(),
            value,
            struct_ptr,
            offset,
        );
    }
    Ok(struct_ptr)
}

/// Lower a named record literal, `Card { column: to, ..card }`, in the
/// order the interpreter runs it: the spread first, then each named
/// field in the order the source writes them, then each field's
/// refinement. A field the source leaves out is read from the spread,
/// which is borrowed as a field read borrows its record; the named
/// values are taken into the record, as a positional constructor takes
/// its arguments.
///
/// The interpreter checks every field the record ends up with, in the
/// order the record holds them: the spread's order when there is one,
/// which is the declaration order, and the source's order when there is
/// not. A field read from the spread already holds its refinement, so
/// only the named fields can fail, in that same order.
#[allow(clippy::too_many_arguments)]
pub fn lower_named_struct_literal(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    def_id: DefId,
    named: &[(String, IrExpr)],
    spread: Option<&IrExpr>,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    span: Span,
) -> Result<ClValue, CodegenError> {
    // A grounded base arrives unwrapped, so a checked spread is the record.
    if spread.is_some_and(|spread| !matches!(spread.ty, Type::Struct(id) if id == def_id)) {
        return Err(CodegenError::cranelift("a spread that is not the record it builds — typecheck should have caught this", span));
    }
    let record = runtime
        .ir_types
        .get(&def_id)
        .ok_or_else(|| CodegenError::cranelift("missing layout for a named record literal", span))?;
    let typeinfo = *runtime
        .struct_typeinfos
        .get(&def_id)
        .ok_or_else(|| CodegenError::cranelift("missing typeinfo for a named record literal", span))?;
    let layout = &record.fields;
    let owner = record.name.as_str();
    let checked = runtime.outage_checked.replace(false);
    let outer_temporaries = runtime.return_temporaries.borrow().len();
    // The spread first, as the interpreter evaluates it first. A spread
    // that is not a bare name is a value of its own, released once its
    // fields are copied, or by the return a later field propagates.
    let base = match spread {
        Some(spread) => {
            let (pointer, borrowed) = lower_container_maybe_borrowed(
                builder, spread, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            if !borrowed {
                builder.declare_value_needs_stack_map(pointer);
                runtime.return_temporaries.borrow_mut().push(pointer);
            }
            Some((pointer, borrowed))
        }
        None => None,
    };
    let mut slots: Vec<Option<ClValue>> = vec![None; layout.len()];
    let mut order = Vec::with_capacity(named.len());
    for (name, value_expr) in named {
        let index = layout
            .iter()
            .position(|field| field.name == *name)
            .ok_or_else(|| CodegenError::cranelift(format!("`{owner}` has no field `{name}`"), span))?;
        let field = &layout[index];
        let value = lower_expr(builder, value_expr, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let value = if field.ty == Type::Float && value_expr.ty == Type::Int {
            builder.ins().fcvt_from_sint(F64, value)
        } else {
            value
        };
        if is_refcounted_type(&field.ty) {
            builder.declare_value_needs_stack_map(value);
            runtime.return_temporaries.borrow_mut().push(value);
        }
        // The checker refuses a field named twice.
        slots[index] = Some(value);
        order.push(index);
    }
    if base.is_some() {
        order.sort_unstable();
    }
    for index in order {
        let value = slots[index].expect("a named field was lowered");
        super::hold_refinement(builder, module, runtime, owner, &layout[index], value, checked, span)?;
    }
    for (index, field) in layout.iter().enumerate() {
        if slots[index].is_some() {
            continue;
        }
        let Some((pointer, _)) = base else {
            return Err(CodegenError::cranelift(format!("`{owner}` is built without its field `{}`", field.name), span));
        };
        let offset = (index as i32) * STRUCT_FIELD_SLOT_BYTES;
        let value = builder.ins().load(cl_type_for(&field.ty, field.span)?, MemFlags::trusted(), pointer, offset);
        // The new record holds a reference of its own to what it copies.
        if is_refcounted_type(&field.ty) {
            emit_retain(builder, module, runtime, value);
        }
        slots[index] = Some(value);
    }
    runtime.return_temporaries.borrow_mut().truncate(outer_temporaries);
    let size = builder.ins().iconst(I64, struct_payload_bytes(layout.len()));
    let data = module.declare_data_in_func(typeinfo, builder.func);
    let info = builder.ins().symbol_value(I64, data);
    let alloc = module.declare_func_in_func(runtime.alloc_typed, builder.func);
    let call = builder.ins().call(alloc, &[size, info]);
    let struct_ptr = builder.inst_results(call)[0];
    builder.declare_value_needs_stack_map(struct_ptr);
    for (index, value) in slots.into_iter().enumerate() {
        let value = value.expect("every field is named or read from the spread");
        builder.ins().store(MemFlags::trusted(), value, struct_ptr, (index as i32) * STRUCT_FIELD_SLOT_BYTES);
    }
    if let Some((pointer, false)) = base {
        emit_release(builder, module, runtime, pointer);
    }
    Ok(struct_ptr)
}

pub fn lower_result_constructor(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    inner: &IrExpr,
    tag: i64,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    if !is_native_result_type(&expr.ty) {
        return Err(CodegenError::not_supported(
            "`Result<T, E>` construction outside the supported native subset — native lowering currently supports one-word payload shapes only",
            expr.span,
        ));
    }

    let payload_ty = match (&expr.ty, tag) {
        (Type::Result(ok, _), RESULT_TAG_OK) => &**ok,
        (Type::Result(_, err), RESULT_TAG_ERR) => &**err,
        (Type::Result(_, _), _) => {
            return Err(CodegenError::cranelift(
                format!("invalid native Result tag {tag}"),
                expr.span,
            ))
        }
        _ => {
            return Err(CodegenError::cranelift(
                format!(
                    "Result constructor expression has non-Result type `{}` — typecheck should have caught this",
                    expr.ty.display_name()
                ),
                expr.span,
            ))
        }
    };

    let payload = lower_expr(
        builder,
        inner,
        current_return_ty,
        env,
        func_ids_by_def,
        module,
        runtime,
    )?;
    let payload = if *payload_ty == Type::Float && inner.ty == Type::Int {
        builder.ins().fcvt_from_sint(F64, payload)
    } else {
        payload
    };
    emit_result_wrapper_value(
        builder, module, runtime, &expr.ty, payload, payload_ty, tag, expr.span,
    )
}

pub fn emit_result_wrapper_value(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    result_ty: &Type,
    payload: ClValue,
    payload_ty: &Type,
    tag: i64,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let result_ti_id = runtime
        .result_typeinfos
        .get(result_ty)
        .copied()
        .ok_or_else(|| {
            CodegenError::cranelift(
                format!(
                    "no typeinfo pre-emitted for Result type `{}`",
                    runtime.type_name(&result_ty)
                ),
                span,
            )
        })?;
    let size = builder.ins().iconst(I64, RESULT_PAYLOAD_BYTES);
    let ti_gv = module.declare_data_in_func(result_ti_id, builder.func);
    let ti_addr = builder.ins().symbol_value(I64, ti_gv);
    let alloc_ref = module.declare_func_in_func(runtime.alloc_typed, builder.func);
    let call = builder.ins().call(alloc_ref, &[size, ti_addr]);
    let result_ptr = builder.inst_results(call)[0];
    let tag_val = builder.ins().iconst(I64, tag);
    builder.ins().store(
        cranelift_codegen::ir::MemFlags::trusted(),
        tag_val,
        result_ptr,
        RESULT_TAG_OFFSET,
    );
    let payload_cl_ty = cl_type_for(payload_ty, span)?;
    builder.ins().store(
        cranelift_codegen::ir::MemFlags::trusted(),
        payload,
        result_ptr,
        RESULT_PAYLOAD_OFFSET,
    );
    // Keep `payload_cl_ty` used explicitly for the correctness check
    // above: mismatched payload widths should fail before store.
    let _ = payload_cl_ty;
    Ok(result_ptr)
}

pub fn emit_option_wrapper_value(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    option_ty: &Type,
    payload: ClValue,
    payload_ty: &Type,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let option_ti_id = runtime
        .option_typeinfos
        .get(option_ty)
        .copied()
        .ok_or_else(|| {
            CodegenError::cranelift(
                format!(
                    "no typeinfo pre-emitted for wide Option type `{}`",
                    runtime.type_name(&option_ty)
                ),
                span,
            )
        })?;
    let size = builder.ins().iconst(I64, OPTION_PAYLOAD_BYTES);
    let ti_gv = module.declare_data_in_func(option_ti_id, builder.func);
    let ti_addr = builder.ins().symbol_value(I64, ti_gv);
    let alloc_ref = module.declare_func_in_func(runtime.alloc_typed, builder.func);
    let call = builder.ins().call(alloc_ref, &[size, ti_addr]);
    let option_ptr = builder.inst_results(call)[0];
    let payload_cl_ty = cl_type_for(payload_ty, span)?;
    builder.ins().store(
        cranelift_codegen::ir::MemFlags::trusted(),
        payload,
        option_ptr,
        OPTION_PAYLOAD_OFFSET,
    );
    let _ = payload_cl_ty;
    Ok(option_ptr)
}

pub fn lower_string_literal(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    s: &str,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let id = runtime.next_literal_id();
    let symbol_name = format!("corvid_lit_{id}");
    let bytes = s.as_bytes();
    let len = bytes.len() as i64;
    let total = 32 + bytes.len();
    let mut data = vec![0u8; total];
    // refcount = i64::MIN (immortal)
    data[0..8].copy_from_slice(&i64::MIN.to_le_bytes());
    // typeinfo_ptr (offset 8) — relocation below points it at
    // `corvid_typeinfo_String` so runtime tracers can dispatch
    // uniformly through the same typeinfo path as heap-allocated
    // strings.
    // bytes_ptr placeholder at offset 16 — written by the relocation
    // length at offset 24
    data[24..32].copy_from_slice(&len.to_le_bytes());
    // bytes at offset 32
    if !bytes.is_empty() {
        data[32..].copy_from_slice(bytes);
    }

    let data_id = module
        .declare_data(&symbol_name, Linkage::Local, false, false)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare literal `{symbol_name}`: {e}"), span)
        })?;
    let mut desc = DataDescription::new();
    desc.set_align(8);
    desc.define(data.into_boxed_slice());
    // typeinfo_ptr at offset 8 → &corvid_typeinfo_String
    let ti_gv = module.declare_data_in_data(runtime.string_typeinfo, &mut desc);
    desc.write_data_addr(8, ti_gv, 0);
    // Self-relative relocation: at offset 16, write the address of
    // (this same symbol + 32) so `bytes_ptr` points at the inline bytes.
    let self_gv = module.declare_data_in_data(data_id, &mut desc);
    desc.write_data_addr(16, self_gv, 32);
    module.define_data(data_id, &desc).map_err(|e| {
        CodegenError::cranelift(format!("define literal `{symbol_name}`: {e}"), span)
    })?;

    // The String value is the address of the descriptor (symbol + 16),
    // matching what `corvid_alloc` returns for heap strings.
    let gv = module.declare_data_in_func(data_id, builder.func);
    let symbol_addr = builder.ins().symbol_value(I64, gv);
    Ok(builder.ins().iadd_imm(symbol_addr, 16))
}
