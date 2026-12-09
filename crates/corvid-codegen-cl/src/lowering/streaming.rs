//! Streaming agents in native code (native streamed prompts NS-6b): an
//! agent whose body `yield`s makes its stream by running, as its reader
//! asks for items. The runtime runs the body as a coroutine
//! (`ffi_bridge/generator_stream.rs`); this module compiles what it runs.
//!
//! - Each streaming agent gets an entry, `(args: *const i64) -> ()`, which
//!   takes the call's arguments from a buffer and runs the agent's compiled
//!   function. A streaming agent owns every argument (the ownership pass
//!   makes its parameters `Owned`), so the entry hands each over as a call
//!   would, and nothing is left to release.
//! - A call to a streaming agent does not run it: it writes the arguments
//!   into a buffer and opens the stream with `corvid_stream_generate`,
//!   which keeps them until the body runs.
//! - `yield value` hands the item to the reader with `corvid_stream_yield`.
//!   The outage expansion places a test after it, which unwinds the body
//!   when its stream is let go.

use super::*;
use corvid_ir::IrFile;

/// Declares each streaming agent's entry, before any body is lowered, so a
/// call to one can open its stream.
pub(super) fn declare_streaming_entries(module: &mut ObjectModule, ir: &IrFile, runtime: &mut RuntimeFuncs) -> Result<(), CodegenError> {
    for agent in ir.agents.iter().filter(|agent| crate::streaming_agent::agent_yields(agent)) {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        let symbol = format!("{}__stream_entry", mangle_agent_symbol(&agent.name, agent.id));
        let id = module
            .declare_function(&symbol, Linkage::Local, &sig)
            .map_err(|e| CodegenError::cranelift(format!("declare the stream entry of `{}`: {e}", agent.name), agent.span))?;
        runtime.streaming_entries.insert(agent.id, id);
    }
    Ok(())
}

/// Defines each streaming agent's entry: read the arguments, run the body,
/// and let go of what the body returned, which is no stream of its own.
pub(super) fn define_streaming_entries(
    module: &mut ObjectModule,
    ir: &IrFile,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    runtime: &RuntimeFuncs,
) -> Result<(), CodegenError> {
    for agent in ir.agents.iter() {
        let Some(&entry_id) = runtime.streaming_entries.get(&agent.id) else { continue };
        let body_id = *func_ids_by_def.get(&agent.id).expect("every agent is declared before its stream entry");
        let mut ctx = Context::new();
        ctx.func = Function::with_name_signature(
            UserFuncName::user(0, entry_id.as_u32()),
            module.declarations().get_function_decl(entry_id).signature.clone(),
        );
        let mut bctx = FunctionBuilderContext::new();
        {
            let mut builder = FunctionBuilder::new(&mut ctx.func, &mut bctx);
            let block = builder.create_block();
            builder.append_block_params_for_function_params(block);
            builder.switch_to_block(block);
            builder.seal_block(block);
            let buffer = builder.block_params(block)[0];
            let mut args = Vec::with_capacity(agent.params.len());
            for (index, param) in agent.params.iter().enumerate() {
                let word = builder.ins().load(I64, MemFlags::trusted(), buffer, (index * 8) as i32);
                args.push(match cl_type_for(&param.ty, param.span)? {
                    I8 => builder.ins().ireduce(I8, word),
                    F64 => builder.ins().bitcast(F64, MemFlags::new(), word),
                    _ => word,
                });
            }
            let body = module.declare_func_in_func(body_id, builder.func);
            // The agent's own `@budget` holds the body as it spends, on the
            // coroutine's observation stack (NS-6b-3b), as a caller's budget
            // scope holds an ordinary agent's call.
            if let Some(bound) = agent.cost_budget {
                emit_budget_scope_begin(&mut builder, module, runtime, bound, agent.span)?;
            }
            let call = builder.ins().call(body, &args);
            if agent.cost_budget.is_some() {
                emit_budget_scope_end(&mut builder, module, runtime);
            }
            // The body returns a null stream when it ends; anything else is
            // a stream it made and handed back, which nothing reads.
            if let Some(&returned) = builder.inst_results(call).first() {
                emit_release(&mut builder, module, runtime, returned);
            }
            // Without the ownership pass, a callee retains what it owns and
            // its caller releases what it passed; the entry is that caller.
            if !runtime.dup_drop_enabled {
                for (value, param) in args.iter().zip(&agent.params) {
                    if is_refcounted_type(&param.ty) {
                        emit_release(&mut builder, module, runtime, *value);
                    }
                }
            }
            builder.ins().return_(&[]);
            builder.finalize();
        }
        define_function_with_stack_maps(module, entry_id, &mut ctx, runtime, agent.span, &format!("stream entry of `{}`", agent.name))?;
    }
    Ok(())
}

/// Opens the stream of a call to the streaming agent with `entry`: the
/// arguments, each an owned value the stream keeps, written into a buffer.
pub(super) fn lower_streaming_call(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    entry: FuncId,
    args: &[ClValue],
    item_ty: &Type,
) -> ClValue {
    let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, (args.len().max(1) * 8) as u32, 3));
    for (index, value) in args.iter().enumerate() {
        let word = match builder.func.dfg.value_type(*value) {
            I8 => builder.ins().uextend(I64, *value),
            F64 => builder.ins().bitcast(I64, MemFlags::new(), *value),
            _ => *value,
        };
        builder.ins().stack_store(word, slot, (index * 8) as i32);
    }
    let buffer = builder.ins().stack_addr(I64, slot, 0);
    let entry_ref = module.declare_func_in_func(entry, builder.func);
    let entry_addr = builder.ins().func_addr(I64, entry_ref);
    let argc = builder.ins().iconst(I64, args.len() as i64);
    let counted = builder.ins().iconst(I64, i64::from(is_refcounted_type(item_ty)));
    let generate = module.declare_func_in_func(runtime.stream_generate, builder.func);
    let call = builder.ins().call(generate, &[entry_addr, buffer, argc, counted]);
    builder.inst_results(call)[0]
}

/// Hands `value`, the item `yield` evaluated, to the reader. The ownership
/// pass reads a yielded value as consumed, as a returned one is
/// (`dataflow::cfg`), so `value` is an owned reference, a local's included:
/// the pass has already given a local still used later a reference of its
/// own. The reader takes `value` as it is.
pub(super) fn lower_yield(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    value: ClValue,
) {
    let word = match builder.func.dfg.value_type(value) {
        I8 => builder.ins().uextend(I64, value),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        _ => value,
    };
    let yield_ref = module.declare_func_in_func(runtime.stream_yield, builder.func);
    builder.ins().call(yield_ref, &[word]);
}
