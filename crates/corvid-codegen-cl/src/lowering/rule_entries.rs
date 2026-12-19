//! The program's calc rules, handed to the runtime so its decoder can run
//! them on a value it decodes (`docs/proposals/calc-refinements.md`,
//! "Native code, in detail", step b).
//!
//! For each rule's calc the compiler writes an entry that takes the value
//! as the runtime holds a field (64 bits: a pointer, an integer, a float's
//! bits, a boolean's byte), gives the calc the reference it takes, and
//! answers 1 when the rule admits the value. A table of `(definition,
//! entry)` pairs is registered when the program starts
//! (`corvid_register_rules`), and the decode plan names each rule's
//! definition, so the runtime finds the entry from the plan alone.

use super::*;

/// Define each rule's entry and the table of them, and keep the table for
/// [`emit_register_rules`]. Nothing when the program has no rule.
pub(super) fn define_rule_entries(module: &mut ObjectModule, ir: &IrFile, runtime: &mut RuntimeFuncs) -> Result<(), CodegenError> {
    let mut rules: Vec<DefId> = Vec::new();
    for ty in &ir.types {
        let fields = ty.fields.iter().chain(ty.variants.iter().flat_map(|variant| variant.fields.iter()));
        for field in fields {
            if let Some(id) = field.refinement.as_ref().and_then(|refinement| refinement.calc()).and_then(|rule| rule.def_id) {
                if !rules.contains(&DefId(id)) {
                    rules.push(DefId(id));
                }
            }
        }
    }
    if rules.is_empty() {
        return Ok(());
    }
    let mut entries = Vec::with_capacity(rules.len());
    for calc in &rules {
        let agent = ir
            .agents
            .iter()
            .find(|agent| agent.id == *calc)
            .ok_or_else(|| CodegenError::cranelift("internal compiler error: a rule's calc is not in the program", Span::new(0, 0)))?;
        entries.push((*calc, define_entry(module, agent, runtime)?));
    }

    let span = Span::new(0, 0);
    let mut table = DataDescription::new();
    table.set_align(8);
    let mut bytes = vec![0u8; entries.len() * 16];
    for (index, (calc, _)) in entries.iter().enumerate() {
        bytes[index * 16..index * 16 + 8].copy_from_slice(&i64::from(calc.0).to_le_bytes());
    }
    table.define(bytes.into_boxed_slice());
    for (index, (_, entry)) in entries.iter().enumerate() {
        let entry = module.declare_func_in_data(*entry, &mut table);
        table.write_function_addr((index * 16 + 8) as u32, entry);
    }
    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);
    let table_id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(table_id, &table).map_err(error)?;
    runtime.rules.entries = Some((table_id, entries.len() as i64));
    Ok(())
}

/// Register the program's rules with the runtime, where it starts.
pub(super) fn emit_register_rules(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let Some((table, count)) = runtime.rules.entries else { return };
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let count = builder.ins().iconst(I64, count);
    let register = module.declare_func_in_func(runtime.rules.register, builder.func);
    builder.ins().call(register, &[table, count]);
}

/// The entry for the rule `calc`: `(bits) -> 0 or 1`.
fn define_entry(module: &mut ObjectModule, calc: &IrAgent, runtime: &RuntimeFuncs) -> Result<FuncId, CodegenError> {
    let span = calc.span;
    let [param] = calc.params.as_slice() else {
        return Err(CodegenError::cranelift(format!("internal compiler error: the rule `{}` does not take one value", calc.name), span));
    };
    let mut signature = module.make_signature();
    signature.params.push(AbiParam::new(I64));
    signature.returns.push(AbiParam::new(I64));
    let entry = module
        .declare_function(&format!("corvid_rule_entry_{}", calc.id.0), Linkage::Local, &signature)
        .map_err(|e| CodegenError::cranelift(format!("declare the entry of rule `{}`: {e}", calc.name), span))?;
    let target = *runtime.rules.functions.get(&calc.id).ok_or_else(|| {
        CodegenError::cranelift(format!("internal compiler error: the rule `{}` is not compiled", calc.name), span)
    })?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, entry.as_u32()), signature);
    let mut builder_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let block = builder.create_block();
        builder.append_block_params_for_function_params(block);
        builder.switch_to_block(block);
        builder.seal_block(block);
        let bits = builder.block_params(block)[0];
        let value = match cl_type_for(&param.ty, span)? {
            I64 => bits,
            F64 => builder.ins().bitcast(F64, MemFlags::new(), bits),
            narrow => builder.ins().ireduce(narrow, bits),
        };
        // The calc takes its parameter as any call does: one it owns is
        // given a reference of its own, one it borrows is lent.
        let borrowed = runtime
            .agent_borrow_sigs
            .get(&calc.id)
            .and_then(|borrows| borrows.first())
            .is_some_and(|borrow| matches!(borrow, corvid_ir::ParamBorrow::Borrowed));
        if is_refcounted_type(&param.ty) && !borrowed {
            emit_retain(&mut builder, module, runtime, value);
        }
        let target = module.declare_func_in_func(target, builder.func);
        let call = builder.ins().call(target, &[value]);
        let admitted = builder.inst_results(call)[0];
        let admitted = builder.ins().uextend(I64, admitted);
        builder.ins().return_(&[admitted]);
        builder.finalize();
    }
    define_function_with_stack_maps(module, entry, &mut ctx, runtime, span, &format!("the entry of rule `{}`", calc.name))?;
    Ok(entry)
}
