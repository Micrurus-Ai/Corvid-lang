//! A runtime-owned call from native code (native dispatch): a connector
//! operation, or a tool the runtime implements.
//!
//! Native code does not send the request itself. It encodes each
//! argument with the public JSON mapping, the form the interpreter's
//! connector calls use, and hands the call to `corvid_runtime_call`,
//! which runs `Runtime::call_tool`: the same recording, replay, secret
//! redaction, HTTP policy, timeouts, redirects, `HttpExchange` records and
//! `on failure` mapping the interpreter gets. The runtime decodes the
//! answer into the declared return type with the plan embedded here.
//! See `docs/proposals/native-dispatch.md`.

use super::*;
use super::expr::lower_container_maybe_borrowed;
use super::public_json::{json_plan, lower_encode_by_plan, lower_tool_argument_encode, native_declared_call_types, native_runtime_call_types};

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_runtime_call(
    builder: &mut FunctionBuilder,
    tool: &corvid_ir::IrTool,
    args: &[IrExpr],
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    // Whether a refined argument's failure may be held: a hoisted call in
    // a library, whose test follows. The runtime then skips the call.
    holds: bool,
) -> Result<ClValue, CodegenError> {
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    // A `std:db` call passes its handle apart, as the runtime's own object,
    // and every other argument as JSON.
    let db_call = corvid_runtime::ffi_bridge::db_exports::is_native_db_tool(&tool.name);
    // So does a std:json builder call its builder.
    let builder_call = corvid_runtime::json::is_builder_tool(&tool.name);
    // A call the program declares (a tool of its own, a connector
    // operation) is one that is not among the runtime's own tools.
    let declared = !corvid_runtime::runtime::is_native_runtime_tool(&tool.name);
    let judged = if declared { native_declared_call_types(tool, &types) } else { native_runtime_call_types(tool, &types) };
    if !judged {
        return Err(CodegenError::not_supported(
            format!("`{}` sends or reads a type with no native JSON form; use the interpreter tier", tool.name),
            expr.span,
        ));
    }

    // Arguments: each encoded as public JSON text. A computed argument
    // lives until the call returns. A tool that takes a secret gets each
    // argument twice: the recorded form every record of the call holds,
    // with `<redacted>` in a secret's place, and the revealed form only
    // its implementation receives (N3c).
    let name = super::prompt::emit_string_const(builder, module, runtime, &tool.name, expr.span)?;
    let types_by_id: HashMap<DefId, &corvid_ir::IrType> = runtime.ir_types.iter().map(|(id, ty)| (*id, ty)).collect();
    let takes_secret = tool.params.iter().any(|p| corvid_ir::holds_secret(&p.ty, &types_by_id));
    let outer_temporaries = runtime.return_temporaries.borrow().len();
    let mut encoded = Vec::with_capacity(args.len());
    let mut revealed = Vec::new();
    let mut handle = None;
    for (arg, param) in args.iter().zip(&tool.params) {
        let (value, borrowed) = lower_container_maybe_borrowed(
            builder, arg, current_return_ty, env, func_ids_by_def, module, runtime,
        )?;
        if !borrowed && is_refcounted_type(&arg.ty) {
            runtime.return_temporaries.borrow_mut().push(value);
        }
        if (db_call && param.ty == Type::DbHandle) || (builder_call && param.ty == Type::JsonBuilder) {
            handle = Some(value);
            continue;
        }
        // Checked before the tool runs, so its implementation never sees
        // an out-of-range value (parameter refinements PR-2).
        // A grounded number's refinement is checked on the number.
        let checked = if crate::grounded_scalar(&param.ty) {
            super::expr::read_grounded_number(builder, value, super::expr::ungrounded(&param.ty))
        } else {
            value
        };
        super::expr::hold_parameter_refinement(builder, module, runtime, &tool.name, param, checked, holds, arg.span)?;
        // A value with no JSON form (a NaN Float) may be held only while
        // encoding, after the argument is lowered (LF-2).
        if holds {
            super::expr::set_runtime_may_hold(builder, module, runtime, true);
        }
        if takes_secret {
            encoded.push(lower_tool_argument_encode(builder, module, runtime, name, &param.ty, value, false, arg.span)?);
            revealed.push(lower_tool_argument_encode(builder, module, runtime, name, &param.ty, value, true, arg.span)?);
        } else {
            // Judged with the call above, which is where a `JsonValue`
            // argument of a standard read is accepted.
            encoded.push(lower_encode_by_plan(builder, module, runtime, &param.ty, value, arg.span)?);
        }
        if holds {
            super::expr::set_runtime_may_hold(builder, module, runtime, false);
        }
    }
    let store_texts = |builder: &mut FunctionBuilder, texts: &[ClValue]| {
        let slots = builder.create_sized_stack_slot(clir::StackSlotData::new(
            clir::StackSlotKind::ExplicitSlot,
            (texts.len().max(1) * 8) as u32,
            3,
        ));
        for (index, text) in texts.iter().enumerate() {
            builder.ins().stack_store(*text, slots, (index * 8) as i32);
        }
        builder.ins().stack_addr(I64, slots, 0)
    };
    let args_ptr = store_texts(builder, &encoded);
    // `corvid_db_call` and `corvid_json_builder_call` take the handle where
    // `corvid_runtime_call` takes the revealed texts; neither takes a
    // secret.
    let revealed_ptr = match handle {
        Some(handle) => handle,
        None if takes_secret => store_texts(builder, &revealed),
        None => builder.ins().iconst(I64, 0),
    };
    let arg_count = builder.ins().iconst(I64, encoded.len() as i64);

    // The answer, decoded by the runtime into the declared return type.
    // A builder the runtime answers is its own object, with no plan.
    let (plan, plan_len, table) = if builder_call && tool.return_ty == Type::JsonBuilder {
        let null = builder.ins().iconst(I64, 0);
        (null, null, null)
    } else {
        let (plan, plan_len, table) = json_plan(module, runtime, &tool.return_ty, expr.span)?;
        let plan = module.declare_data_in_func(plan, builder.func);
        let plan = builder.ins().symbol_value(I64, plan);
        let plan_len = builder.ins().iconst(I64, plan_len);
        let table = module.declare_data_in_func(table, builder.func);
        (plan, plan_len, builder.ins().symbol_value(I64, table))
    };
    let payload_slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8, 3));
    let payload = builder.ins().stack_addr(I64, payload_slot, 0);

    // Whether the tool's effects can all be undone: a parallel arm's gate
    // stops a cancelled arm before a reversible call, never past a
    // non-reversible one (native parallel arms NP-3b).
    let reversible = builder.ins().iconst(I64, i64::from(tool.effect_reversible));
    let (place, place_len) = emit_call_place(builder, module, runtime, expr.span)?;
    let callee = if db_call {
        runtime.db_call
    } else if builder_call {
        runtime.json_builder_call
    } else {
        runtime.runtime_call
    };
    let call_ref = module.declare_func_in_func(callee, builder.func);
    builder.ins().call(
        call_ref,
        &[name, args_ptr, arg_count, plan, plan_len, table, payload, revealed_ptr, reversible, place, place_len],
    );

    for text in encoded.into_iter().chain(revealed) {
        emit_release(builder, module, runtime, text);
    }
    for value in runtime.return_temporaries.borrow_mut().drain(outer_temporaries..).rev() {
        emit_release(builder, module, runtime, value);
    }
    emit_release(builder, module, runtime, name);

    let bits = builder.ins().stack_load(I64, payload_slot, 0);
    Ok(match cl_type_for(&tool.return_ty, expr.span)? {
        I8 => builder.ins().ireduce(I8, bits),
        F64 => builder.ins().bitcast(F64, MemFlags::new(), bits),
        _ => bits,
    })
}

/// The lines that show where `span` is written, as the interpreter shows
/// it (`ProgramSources::place_of`), or `None` when the compiler has no
/// sources or the agent is one the compiler made, whose spans belong to
/// another.
fn place_text(runtime: &RuntimeFuncs, span: Span) -> Option<String> {
    runtime.sources.as_ref().zip(runtime.current_agent.get()).and_then(|(sources, agent)| {
        sources.place_of(runtime.agent_modules.get(&agent).map(|path| path.as_path()), span)
    })
}

/// The address of the record a run-time error at `span` stops with
/// (`corvid_runtime::ffi_bridge::stop_place_record`): the line of the
/// root file, or 0 when the agent is not in the root file, then the lines
/// [`place_text`] gives. 0 when there is no place to show.
pub(super) fn emit_stop_place(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let Some(shown) = place_text(runtime, span) else {
        return Ok(builder.ins().iconst(I64, 0));
    };
    let line = if runtime.line_known.get() { corvid_ir::line_of(&runtime.line_starts, span.start) } else { 0 };
    let record = corvid_runtime::ffi_bridge::stop_place_record(i64::from(line), &shown);
    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);
    let mut data = DataDescription::new();
    data.define(record.into_boxed_slice());
    let id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(id, &data).map_err(error)?;
    let global = module.declare_data_in_func(id, builder.func);
    Ok(builder.ins().symbol_value(I64, global))
}

/// The lines that show where the call at `span` is written, as static text
/// in the binary, and their length: the interpreter's lines for the same
/// call (`ProgramSources::place_of`), so a failure nothing catches reads
/// alike on both engines. Null and 0 when the compiler has no sources, or
/// the agent is one the compiler made, whose spans belong to another.
pub(super) fn emit_call_place(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    span: Span,
) -> Result<(ClValue, ClValue), CodegenError> {
    let Some(place) = place_text(runtime, span) else {
        let null = builder.ins().iconst(I64, 0);
        return Ok((null, null));
    };
    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);
    let mut data = DataDescription::new();
    data.define(place.clone().into_bytes().into_boxed_slice());
    let id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(id, &data).map_err(error)?;
    let global = module.declare_data_in_func(id, builder.func);
    let address = builder.ins().symbol_value(I64, global);
    let length = builder.ins().iconst(I64, place.len() as i64);
    Ok((address, length))
}
