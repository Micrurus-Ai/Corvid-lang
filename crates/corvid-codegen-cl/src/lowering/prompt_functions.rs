//! The functions a native prompt lets its model call: the table the call
//! passes to the runtime, and the adapter the compiler writes for each
//! function (`corvid_runtime::ffi_bridge::prompt_functions_native` reads
//! both). Which calls get here is decided once, in
//! `crate::prompt_functions_support`.

use super::*;
use corvid_ir::IrPrompt;
use serde_json::json;

/// Words in each function's row of the table.
const ROW_WORDS: usize = 6;

/// What a trace records for a function argument: the placeholder the
/// interpreter records, which carries no code.
pub(super) fn trace_placeholder(ty: &Type) -> String {
    let arity = match ty {
        Type::Function { params, .. } => params.len(),
        _ => 0,
    };
    json!({"tag": "closure_opaque_sentinel", "arity": arity}).to_string()
}

/// The table of `prompt`'s functions for this call, and how many rows it
/// has: a null table and zero for a prompt that takes none. Each function
/// value in `values` is lent for the call; the caller still owns it.
pub(super) fn lower_table(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    prompt: &IrPrompt,
    values: &[ClValue],
    span: Span,
) -> Result<(ClValue, ClValue), CodegenError> {
    let functions: Vec<usize> = prompt
        .params
        .iter()
        .enumerate()
        .filter(|(_, param)| matches!(param.ty, Type::Function { .. }))
        .map(|(index, _)| index)
        .collect();
    if functions.is_empty() {
        let none = builder.ins().iconst(I64, 0);
        return Ok((none, none));
    }
    let types_by_id: HashMap<DefId, &corvid_ir::IrType> = runtime.ir_types.iter().map(|(k, v)| (*k, v)).collect();
    let table = builder.create_sized_stack_slot(clir::StackSlotData::new(
        clir::StackSlotKind::ExplicitSlot,
        (functions.len() * ROW_WORDS * 8) as u32,
        3,
    ));
    for (row, index) in functions.iter().enumerate() {
        let param = &prompt.params[*index];
        let Type::Function { params: types, ret, .. } = &param.ty else {
            unreachable!("filtered above")
        };
        // The definition is finished by the runtime once it reads the
        // value's parameter names: here, the name the model calls it by and
        // each parameter's schema, in order.
        let schemas: Vec<serde_json::Value> =
            types.iter().map(|ty| corvid_prompt_format::schema_for(ty, &types_by_id)).collect();
        let definition = json!({"name": param.name, "schemas": schemas});
        let base = (row * ROW_WORDS * 8) as i32;
        let text = super::prompt::emit_string_const(builder, module, runtime, &definition.to_string(), span)?;
        builder.ins().stack_store(text, table, base);
        let arity = builder.ins().iconst(I64, types.len() as i64);
        builder.ins().stack_store(arity, table, base + 8);
        let plans = builder.create_sized_stack_slot(clir::StackSlotData::new(
            clir::StackSlotKind::ExplicitSlot,
            (types.len().max(1) * 3 * 8) as u32,
            3,
        ));
        for (p, ty) in types.iter().enumerate() {
            let (plan, plan_len, typeinfos) = super::public_json::json_plan(module, runtime, ty, span)?;
            let plan = module.declare_data_in_func(plan, builder.func);
            let plan = builder.ins().symbol_value(I64, plan);
            let plan_len = builder.ins().iconst(I64, plan_len);
            let typeinfos = module.declare_data_in_func(typeinfos, builder.func);
            let typeinfos = builder.ins().symbol_value(I64, typeinfos);
            let at = (p * 3 * 8) as i32;
            builder.ins().stack_store(plan, plans, at);
            builder.ins().stack_store(plan_len, plans, at + 8);
            builder.ins().stack_store(typeinfos, plans, at + 16);
        }
        let plans = builder.ins().stack_addr(I64, plans, 0);
        builder.ins().stack_store(plans, table, base + 16);
        let adapter = adapter(module, runtime, &param.ty, ret, span)?;
        let adapter = module.declare_func_in_func(adapter, builder.func);
        let adapter = builder.ins().func_addr(I64, adapter);
        builder.ins().stack_store(adapter, table, base + 24);
        builder.ins().stack_store(values[*index], table, base + 32);
        let names = names_table(module, runtime, span)?;
        let names = module.declare_data_in_func(names, builder.func);
        let names = builder.ins().symbol_value(I64, names);
        builder.ins().stack_store(names, table, base + 40);
    }
    let table = builder.ins().stack_addr(I64, table, 0);
    let count = builder.ins().iconst(I64, functions.len() as i64);
    Ok((table, count))
}

/// The table of every function value's parameter names, by its code,
/// declared the first time a prompt needs it.
fn names_table(module: &mut ObjectModule, runtime: &RuntimeFuncs, span: Span) -> Result<cranelift_module::DataId, CodegenError> {
    if let Some(table) = runtime.function_names_table.get() {
        return Ok(table);
    }
    let table = module
        .declare_anonymous_data(false, false)
        .map_err(|e| CodegenError::cranelift(e.to_string(), span))?;
    runtime.function_names_table.set(Some(table));
    Ok(table)
}

/// Defines the table of function value names, once every function is
/// compiled, when a prompt used it. It is a count, then three words per
/// function value: its code, and where and how long the JSON of what a
/// prompt needs to know of it is ([`super::runtime::FunctionValueName`]) (`corvid_runtime::ffi_bridge::prompt_functions_native`
/// reads it).
pub(super) fn define_names_table(module: &mut ObjectModule, runtime: &RuntimeFuncs) -> Result<(), CodegenError> {
    let Some(table) = runtime.function_names_table.get() else {
        return Ok(());
    };
    let entries = runtime.function_value_names.borrow();
    let header = 8;
    let row = 24;
    let pool_start = header + entries.len() * row;
    let mut bytes = vec![0u8; pool_start];
    bytes[..8].copy_from_slice(&(entries.len() as u64).to_le_bytes());
    let mut places = Vec::with_capacity(entries.len());
    for (index, (_, known)) in entries.iter().enumerate() {
        let text = known.to_json();
        let at = header + index * row;
        places.push((at, bytes.len()));
        bytes[at + 16..at + 24].copy_from_slice(&(text.len() as u64).to_le_bytes());
        bytes.extend_from_slice(text.as_bytes());
    }
    let mut description = cranelift_module::DataDescription::new();
    description.set_align(8);
    description.define(bytes.into_boxed_slice());
    let this = module.declare_data_in_data(table, &mut description);
    for ((func, _), (at, text)) in entries.iter().zip(places) {
        let code = module.declare_func_in_data(*func, &mut description);
        description.write_function_addr(at as u32, code);
        description.write_data_addr(at as u32 + 8, this, text as i64);
    }
    module
        .define_data(table, &description)
        .map_err(|e| CodegenError::cranelift(e.to_string(), Span::new(0, 0)))
}

/// `adapter(function value, argument slots) -> text`: loads each argument
/// from its slot in its machine type, calls the function value, and writes
/// the result as the text the model reads. Each argument is given to the
/// function and the function value is lent, the rule every call through a
/// function value follows; the result is released once written. A failure
/// inside the function is left held, and nothing is written.
fn adapter(module: &mut ObjectModule, runtime: &RuntimeFuncs, ty: &Type, ret: &Type, span: Span) -> Result<FuncId, CodegenError> {
    let Type::Function { params, .. } = ty else {
        return Err(CodegenError::cranelift("a prompt function's type is not a function type", span));
    };
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(I64));
    sig.params.push(AbiParam::new(I64));
    sig.returns.push(AbiParam::new(I64));
    let func = module
        .declare_anonymous_function(&sig)
        .map_err(|e| CodegenError::cranelift(e.to_string(), span))?;
    let mut ctx = Context::new();
    ctx.func = clir::Function::with_name_signature(clir::UserFuncName::user(0, func.as_u32()), sig);
    let mut builder_ctx = FunctionBuilderContext::new();
    let mut inner = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
    let entry = inner.create_block();
    inner.append_block_params_for_function_params(entry);
    inner.switch_to_block(entry);
    inner.seal_block(entry);
    let (value, slots) = {
        let params = inner.block_params(entry);
        (params[0], params[1])
    };
    let mut operands = vec![value];
    for (index, param) in params.iter().enumerate() {
        let layout = cl_type_for(param, span)?;
        operands.push(inner.ins().load(layout, MemFlags::trusted(), slots, (index * 8) as i32));
    }
    let called = inner.import_signature(super::function_value_signature(module, ty, span)?);
    let address = inner.ins().load(I64, MemFlags::trusted(), value, 0);
    let call = inner.ins().call_indirect(called, address, &operands);
    let result = inner.inst_results(call)[0];
    if is_refcounted_type(ret) {
        inner.declare_value_needs_stack_map(result);
    }
    // A function that failed left its failure held and answered nothing:
    // nothing is written, and the runtime reads the failure.
    let flag = module.declare_data_in_func(runtime.outage_flag, inner.func);
    let flag = inner.ins().symbol_value(I64, flag);
    let held = inner.ins().load(I8, MemFlags::trusted(), flag, 0);
    let failed = inner.create_block();
    let answered = inner.create_block();
    inner.ins().brif(held, failed, &[], answered, &[]);
    inner.switch_to_block(failed);
    inner.seal_block(failed);
    let nothing = inner.ins().iconst(I64, 0);
    inner.ins().return_(&[nothing]);
    inner.switch_to_block(answered);
    inner.seal_block(answered);
    let text = super::public_json::lower_shown_to_a_model_encode(&mut inner, module, runtime, ret, result, span)?;
    if is_refcounted_type(ret) {
        emit_release(&mut inner, module, runtime, result);
    }
    inner.ins().return_(&[text]);
    inner.finalize();
    define_function_with_stack_maps(module, func, &mut ctx, runtime, span, "prompt function adapter")?;
    Ok(func)
}
