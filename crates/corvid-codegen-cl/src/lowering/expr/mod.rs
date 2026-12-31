use super::*;

mod callback;
pub(in crate::lowering) use callback::signature as function_value_signature;
mod binop;
mod constructors;
mod decimal;
mod form;
mod grounded_number;
mod grounded_option;
mod list_append;
mod match_value;
mod operand;
mod overflow;
mod refinement;
mod rule_check;
mod scalar_call;
mod stream_fan_out;
mod try_propagate;
mod try_retry;
mod unwrap_or;
pub use form::native_form_call;
pub(super) use binop::{
    lower_binop_strict, lower_binop_wrapping, lower_short_circuit, lower_unop, lower_unop_wrapping,
};
pub(super) use constructors::{
    emit_grounded_value_attestation, emit_option_wrapper_value, emit_result_wrapper_value,
    lower_result_constructor, lower_string_literal, lower_struct_constructor,
};
pub(super) use grounded_number::{attach_gathered_sources, give_sources, lower_grounded_operator, read_grounded_number, take_grounded_number, ungrounded};
pub(super) use grounded_option::{hold_grounded_option, take_grounded_option};
pub(super) use list_append::emit_list_append;
pub(super) use operand::{
    lower_container_maybe_borrowed, lower_string_binop_with_ownership,
    lower_string_operand_maybe_borrowed,
};
pub(super) use overflow::{record_float_answer, trap_if, trap_if_kind, with_overflow_trap};
pub(super) use scalar_call::combine_text_scalar_values;
pub(super) use refinement::{hold_parameter_refinement, hold_refinement};
pub(super) use try_propagate::{lower_try_propagate_option, lower_try_propagate_result};
pub(super) use try_retry::{lower_try_retry_option, lower_try_retry_result};

fn allocate_slots(
    builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs,
    element: &Type, capacity: ClValue, span: Span,
) -> Result<ClValue, CodegenError> {
    let info = runtime.list_typeinfos.get(element).ok_or_else(|| {
        CodegenError::cranelift(format!("missing list element typeinfo for {}", runtime.type_name(&element)), span)
    })?;
    let data = module.declare_data_in_func(*info, builder.func);
    let addr = builder.ins().symbol_value(I64, data);
    let alloc = module.declare_func_in_func(runtime.list_new, builder.func);
    let call = builder.ins().call(alloc, &[capacity, addr]);
    Ok(builder.inst_results(call)[0])
}

/// Set or clear the runtime's `corvid_runtime_may_hold` byte: while it is
/// set, a runtime operation that fails inside a library call holds its
/// failure, since compiled code tests the slot next (LF-3c).
pub(in crate::lowering) fn set_runtime_may_hold(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    may_hold: bool,
) {
    let flag = module.declare_data_in_func(runtime.runtime_may_hold, builder.func);
    let address = builder.ins().symbol_value(I64, flag);
    let byte = builder.ins().iconst(I8, i64::from(may_hold));
    builder.ins().store(MemFlags::trusted(), byte, address, 0);
}

/// The key a model call finds its model by: empty for the program's own
/// file, or the importing module's path from the program's root (native
/// local models NL-6, `corvid_ir::module_key`).
fn model_module_key(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    declared_in: Option<&std::path::Path>,
    name: &str,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let key = match declared_in {
        None => String::new(),
        Some(path) => runtime.root_dir.as_deref().and_then(|root| corvid_ir::module_key(root, path)).ok_or_else(|| {
            CodegenError::not_supported(
                format!("the model `{name}` is imported by a module outside the program's directory, so a native build cannot place it"),
                span,
            )
        })?,
    };
    super::prompt::emit_string_const(builder, module, runtime, &key, span)
}

pub(super) fn checked_list_slot(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    list: ClValue,
    index: ClValue,
    span: Span,
) -> ClValue {
    let held = runtime.arith_held.replace(false);
    let length = builder.ins().load(I64, MemFlags::trusted(), list, 0);
    // Negative signed indices also exceed the length as unsigned integers.
    let valid = builder.ins().icmp(IntCC::UnsignedLessThan, index, length);
    let trap = builder.create_block();
    let next = builder.create_block();
    builder.ins().brif(valid, next, &[], trap, &[]);
    builder.switch_to_block(trap);
    builder.seal_block(trap);
    if held {
        // A read the expansion hoisted in a library (library failures
        // LF-3b): hold the failure and read a zeroed stand-in slot, which
        // the slot test after this statement unwinds past before use.
        let failed = module.declare_func_in_func(runtime.library_index_failed, builder.func);
        builder.ins().call(failed, &[index, length]);
        let stand_in = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8, 3));
        let zero = builder.ins().iconst(I64, 0);
        builder.ins().stack_store(zero, stand_in, 0);
        let address = builder.ins().stack_addr(I64, stand_in, 0);
        let join = builder.create_block();
        builder.append_block_param(join, I64);
        builder.ins().jump(join, &[address.into()]);
        builder.switch_to_block(next);
        builder.seal_block(next);
        let offset = builder.ins().imul_imm(index, 8);
        let buffer = builder.ins().load(I64, MemFlags::trusted(), list, 8);
        let slot = builder.ins().iadd(buffer, offset);
        builder.ins().jump(join, &[slot.into()]);
        builder.switch_to_block(join);
        builder.seal_block(join);
        return builder.block_params(join)[0];
    }
    let report = module.declare_func_in_func(runtime.list_bounds_error, builder.func);
    // Where the read is written; 0 when there is no place to show.
    let place = crate::lowering::runtime_call::emit_stop_place(builder, module, runtime, span).unwrap_or_else(|_| builder.ins().iconst(I64, 0));
    builder.ins().call(report, &[index, length, place]);
    builder.ins().trap(clir::TrapCode::unwrap_user(1));
    builder.switch_to_block(next);
    builder.seal_block(next);
    let offset = builder.ins().imul_imm(index, 8);
    let buffer = builder.ins().load(I64, MemFlags::trusted(), list, 8);
    builder.ins().iadd(buffer, offset)
}

pub(super) fn record_field<'a>(runtime: &'a RuntimeFuncs, ty: &Type, name: &str, span: Span)
    -> Result<(i32, &'a corvid_ir::IrField), CodegenError>
{
    let id = match ty {
        Type::Struct(id) => *id,
        Type::ImportedStruct(imported) => imported.def_id,
        // A grounded record is the record itself at run time (GR-1), and
        // so is an untrusted one: taint is a compile-time mark.
        Type::Grounded(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => return record_field(runtime, inner, name, span),
        _ => return Err(CodegenError::cranelift("field access requires a record", span)),
    };
    let field = runtime.ir_types.get(&id).and_then(|record| {
        record.fields.iter().enumerate().find(|(_, field)| field.name == name)
    });
    field.map(|(i, field)| (i as i32 * STRUCT_FIELD_SLOT_BYTES, field))
        .ok_or_else(|| CodegenError::cranelift(format!("missing native layout for field `{name}`"), span))
}

/// A builtin method grounded by its receiver or an argument (grounded
/// methods GM-2). Each grounded operand is a local the expansion bound, so
/// its pointer is read here without taking a reference, while the local is
/// still alive, and its sources are gathered. The call then runs exactly as
/// it would on plain values, through the lowering its kind already has, and
/// the gathered sources are attached to its result.
///
/// A grounded number operand (GM-4b) is a heap value holding the number.
/// The number is read out of it, without a reference, into a name of its
/// own that only this call sees, and the plain call is given that name: a
/// method borrows its operands, so the grounded number is left for its
/// owner to release.
#[allow(clippy::too_many_arguments)]
fn lower_grounded_method(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    kind: corvid_types::BuiltinMethodKind,
    receiver: &IrExpr,
    args: &[IrExpr],
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let plain = |ty: &Type| match ty {
        Type::Grounded(inner) => (**inner).clone(),
        other => other.clone(),
    };
    let begin = module.declare_func_in_func(runtime.grounded_sources_begin, builder.func);
    builder.ins().call(begin, &[]);
    // The plain operands, and the names the call sees: the caller's, and
    // one more for each grounded number read here.
    let mut plain_operands = Vec::with_capacity(args.len() + 1);
    let mut numbers = env.clone();
    for operand in std::iter::once(receiver).chain(args) {
        if !matches!(operand.ty, Type::Grounded(_)) {
            plain_operands.push(operand.clone());
            continue;
        }
        let IrExprKind::Local { local_id, name } = &operand.kind else {
            return Err(CodegenError::not_supported(
                "a built-in method on a grounded value that is not bound to a name is not yet supported by native code",
                operand.span,
            ));
        };
        let (var, _) = env.get(local_id).ok_or_else(|| {
            CodegenError::cranelift(format!("no variable for local `{name}` — compiler bug"), operand.span)
        })?;
        // A borrowed read: no reference is taken, and the call below is
        // what consumes the local.
        let pointer = builder.use_var(*var);
        let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
        builder.ins().call(add, &[pointer]);
        let inner = plain(&operand.ty);
        let kind = if crate::grounded_scalar(&operand.ty) {
            let number = read_grounded_number(builder, pointer, &inner);
            let layout = cl_type_for(&inner, operand.span)?;
            let number_var = runtime.declare_variable(builder, layout);
            builder.def_var(number_var, number);
            // An id no program local has: they are numbered from zero.
            let local_id = LocalId(u32::MAX - plain_operands.len() as u32);
            numbers.insert(local_id, (number_var, layout));
            IrExprKind::Local { local_id, name: "__corvid_grounded_number".to_owned() }
        } else {
            operand.kind.clone()
        };
        plain_operands.push(IrExpr { kind, ty: inner, span: operand.span });
    }
    // The same call on plain values, so every method kind's own lowering
    // sees what it sees for an ungrounded call.
    let mut plain_operands = plain_operands.into_iter();
    let call = IrExpr {
        kind: IrExprKind::BuiltinMethod {
            kind,
            receiver: Box::new(plain_operands.next().expect("the receiver is the first operand")),
            args: plain_operands.collect(),
        },
        ty: plain(&expr.ty),
        span: expr.span,
    };
    let result = lower_expr(builder, &call, current_return_ty, &numbers, func_ids_by_def, module, runtime)?;
    // A number or boolean result becomes a grounded number (GM-4a).
    attach_gathered_sources(builder, module, runtime, result, &call.ty)
}

/// A map key as the slot the runtime map holds it in: a `Bool`, an `i8`
/// in native code, widened to the slot's width; every other key already
/// fills the slot.
pub(crate) fn map_key_slot(builder: &mut FunctionBuilder, key: ClValue) -> ClValue {
    if builder.func.dfg.value_type(key) == clir::types::I8 {
        builder.ins().uextend(I64, key)
    } else {
        key
    }
}

/// Look `key` up in the native map `map`, reading both and taking neither.
/// The answer is of type `answer`: an `Option` of the value, with a
/// reference of its own when the key is there, or whether it is there.
fn find_in_map(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    map: ClValue,
    key: ClValue,
    answer: &Type,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let find = module.declare_func_in_func(runtime.map_find, builder.func);
    let key = map_key_slot(builder, key);
    let call = builder.ins().call(find, &[map, key]);
    let slot = builder.inst_results(call)[0];
    let Type::Option(element) = answer else {
        return Ok(builder.ins().icmp_imm(IntCC::NotEqual, slot, 0));
    };
    let found = builder.create_block();
    let done = builder.create_block();
    let result = builder.append_block_param(done, I64);
    builder.ins().brif(slot, found, &[], done, &[slot.into()]);
    builder.switch_to_block(found);
    builder.seal_block(found);
    let item = builder.ins().load(I64, MemFlags::trusted(), slot, 0);
    if is_refcounted_type(element) {
        emit_retain(builder, module, runtime, item);
    }
    let some = if option_uses_wrapper(answer) {
        emit_option_wrapper_value(builder, module, runtime, answer, item, element, span)?
    } else {
        item
    };
    builder.ins().jump(done, &[some.into()]);
    builder.switch_to_block(done);
    builder.seal_block(done);
    Ok(result)
}

/// Whether `expr` is a tree of `+`, `-`, `*`, `/` and `%` giving plain
/// `Float`s, whose leaves are only literals and locals of plain `Int` or
/// `Float` type. Working such a tree out runs nothing a program can see
/// and gives the same answers every time, so its answers can be tested
/// once at its root and, only when that fails, worked out again with each
/// operation tested.
fn pure_float_tree(expr: &IrExpr) -> bool {
    let IrExprKind::BinOp { op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod, left, right } = &expr.kind else {
        return false;
    };
    let leaf_or_tree = |operand: &IrExpr| match operand.kind {
        IrExprKind::Literal(_) | IrExprKind::Local { .. } => matches!(operand.ty, Type::Int | Type::Float),
        _ => pure_float_tree(operand),
    };
    expr.ty == Type::Float && leaf_or_tree(left) && leaf_or_tree(right)
}

/// At the root of a pure `Float` tree (`pure_float_tree`), after it is
/// lowered: one test of the tree's running sum, which is NaN exactly when
/// one of its answers is not a finite number. Only on that cold path does
/// the runtime work the tree out again from its leaves
/// (`corvid_float_tree_failed`), with the interpreter's arithmetic, and
/// stop naming the first operation that failed and its values. The cold
/// path reads only the leaves (locals and literals), so nothing the hot
/// path computed is kept alive for it; working the tree out again in
/// compiled code would let the optimizer reuse the hot answers instead.
#[allow(clippy::too_many_arguments)]
fn lower_float_tree_test(
    builder: &mut FunctionBuilder,
    tree: &IrExpr,
    sum: ClValue,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<(), CodegenError> {
    let not_finite = builder.ins().fcmp(FloatCC::Unordered, sum, sum);
    let failure = builder.create_block();
    let success = builder.create_block();
    builder.ins().brif(not_finite, failure, &[], success, &[]);
    builder.set_cold_block(failure);
    builder.switch_to_block(failure);
    builder.seal_block(failure);
    let mut leaves: Vec<&IrExpr> = Vec::new();
    let mut program = String::new();
    let mut operations: Vec<Span> = Vec::new();
    write_float_tree_program(tree, &mut leaves, &mut operations, &mut program);
    let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8 * leaves.len() as u32, 3));
    for (index, leaf) in leaves.iter().enumerate() {
        let mut value = lower_expr(builder, leaf, current_return_ty, env, func_ids_by_def, module, runtime)?;
        if builder.func.dfg.value_type(value) != F64 {
            value = builder.ins().fcvt_from_sint(F64, value);
        }
        builder.ins().stack_store(value, slot, (8 * index) as i32);
    }
    let program = super::prompt::emit_string_const(builder, module, runtime, &program, tree.span)?;
    let leaves_at = builder.ins().stack_addr(I64, slot, 0);
    let count = builder.ins().iconst(I64, leaves.len() as i64);
    // Each operation's place, in the order the program numbers them.
    let places_slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8 * operations.len().max(1) as u32, 3));
    for (index, span) in operations.iter().enumerate() {
        let place = crate::lowering::runtime_call::emit_stop_place(builder, module, runtime, *span)?;
        builder.ins().stack_store(place, places_slot, (8 * index) as i32);
    }
    let places_at = builder.ins().stack_addr(I64, places_slot, 0);
    let failed = module.declare_func_in_func(runtime.float_tree_failed, builder.func);
    builder.ins().call(failed, &[program, leaves_at, count, places_at]);
    // The call stops the run: one of the tree's operations failed.
    builder.ins().trap(clir::TrapCode::INTEGER_OVERFLOW);
    builder.switch_to_block(success);
    builder.seal_block(success);
    Ok(())
}

/// `tree` as the program `corvid_float_tree_failed` reads, in the order it
/// runs: `l<n>` for each leaf (collected into `leaves`) and
/// `<operator>:<n>` for each operation, whose span is the `n`th of
/// `operations`.
fn write_float_tree_program<'a>(tree: &'a IrExpr, leaves: &mut Vec<&'a IrExpr>, operations: &mut Vec<Span>, program: &mut String) {
    use std::fmt::Write;
    match &tree.kind {
        IrExprKind::BinOp { op, left, right } => {
            write_float_tree_program(left, leaves, operations, program);
            write_float_tree_program(right, leaves, operations, program);
            let _ = write!(program, "{}:{} ", corvid_ast::float_arith::symbol(*op), operations.len());
            operations.push(tree.span);
        }
        _ => {
            let _ = write!(program, "l{} ", leaves.len());
            leaves.push(tree);
        }
    }
}

pub(super) fn lower_expr(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    // An untrusted value is its plain type at run time (TM-2): an
    // operator or a method on one lowers as on the plain type.
    if let Some(plain) = crate::untainted_operation(expr) {
        return lower_expr(builder, &plain, current_return_ty, env, func_ids_by_def, module, runtime);
    }
    if crate::grounded_operator(expr) {
        return lower_grounded_operator(builder, expr, current_return_ty, env, func_ids_by_def, module, runtime);
    }
    if let IrExprKind::BuiltinMethod { kind, receiver, args } = &expr.kind {
        if crate::grounded_method_call(&expr.ty, receiver, args) {
            return lower_grounded_method(
                builder, expr, *kind, receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
            );
        }
    }
    // A read out of a grounded map, or by a grounded key, answers a
    // grounded `Option`: the plain read's answer is held and given the
    // map's sources, then the key's, whether the key was there or not
    // (native grounded option GO-3). The map and the key are heap values
    // whose sources are read from their pointers before they are let go.
    if let Some((receiver, index)) = crate::grounded_map_read(expr) {
        let (map, map_borrowed) = lower_container_maybe_borrowed(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let (key, key_borrowed) = lower_container_maybe_borrowed(builder, index, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let answer = ungrounded(&expr.ty);
        let found = find_in_map(builder, module, runtime, map, key, answer, expr.span)?;
        let begin = module.declare_func_in_func(runtime.grounded_sources_begin, builder.func);
        builder.ins().call(begin, &[]);
        let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
        if matches!(receiver.ty, Type::Grounded(_)) {
            builder.ins().call(add, &[map]);
        }
        if matches!(index.ty, Type::Grounded(_)) {
            builder.ins().call(add, &[key]);
        }
        let grounded = attach_gathered_sources(builder, module, runtime, found, answer)?;
        if !key_borrowed { emit_release(builder, module, runtime, key); }
        if !map_borrowed { emit_release(builder, module, runtime, map); }
        return Ok(grounded);
    }
    // `map.remove(key)`: the entry is found as a read finds it, then taken
    // out; its value is the answer's, with the reference the map held.
    if let Some((receiver, index)) = crate::native_map_remove(expr) {
        let (map, map_borrowed) = lower_container_maybe_borrowed(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let (key, key_borrowed) = lower_container_maybe_borrowed(builder, index, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let Type::Option(element) = &expr.ty else {
            return Err(CodegenError::cranelift("`remove` on a map answers an `Option`", expr.span));
        };
        let find = module.declare_func_in_func(runtime.map_find, builder.func);
        let key_slot = map_key_slot(builder, key);
        let call = builder.ins().call(find, &[map, key_slot]);
        let slot = builder.inst_results(call)[0];
        let found = builder.create_block();
        let done = builder.create_block();
        let result = builder.append_block_param(done, I64);
        builder.ins().brif(slot, found, &[], done, &[slot.into()]);
        builder.switch_to_block(found);
        builder.seal_block(found);
        let item = builder.ins().load(I64, MemFlags::trusted(), slot, 0);
        let remove = module.declare_func_in_func(runtime.map_remove_at, builder.func);
        builder.ins().call(remove, &[map, slot]);
        let some = if option_uses_wrapper(&expr.ty) {
            emit_option_wrapper_value(builder, module, runtime, &expr.ty, item, element, expr.span)?
        } else {
            item
        };
        builder.ins().jump(done, &[some.into()]);
        builder.switch_to_block(done);
        builder.seal_block(done);
        if !key_borrowed && is_refcounted_type(&index.ty) { emit_release(builder, module, runtime, key); }
        if !map_borrowed { emit_release(builder, module, runtime, map); }
        return Ok(result);
    }
    if let Some((receiver, index)) = crate::native_string_map_lookup(expr) {
        let (map, map_borrowed) = lower_container_maybe_borrowed(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let (key, key_borrowed) = lower_container_maybe_borrowed(builder, index, current_return_ty, env, func_ids_by_def, module, runtime)?;
        let result = find_in_map(builder, module, runtime, map, key, &expr.ty, expr.span)?;
        // A key held as its value (an `Int`, a `Bool`) has no reference.
        if !key_borrowed && is_refcounted_type(&index.ty) { emit_release(builder, module, runtime, key); }
        if !map_borrowed { emit_release(builder, module, runtime, map); }
        return Ok(result);
    }
    match &expr.kind {
        IrExprKind::Match { scrutinee, arms } => match_value::lower_match(
            builder, expr, scrutinee, arms, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::ParallelFor { .. } => super::parallel::lower_fan_out(
            builder, expr, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        // A named function of any type native code passes; a lambda of the
        // integer shape only, until lambdas are widened.
        IrExprKind::Decl { .. } if crate::native_function_type(&expr.ty, NativeTypeQuestion::Lowering) =>
            callback::create(builder, expr, env, func_ids_by_def, module, runtime),
        IrExprKind::Lambda { body, .. } if crate::native_function_type(&expr.ty, NativeTypeQuestion::Lowering) && crate::native_lambda_locals(body).is_some() =>
            callback::create(builder, expr, env, func_ids_by_def, module, runtime),
        IrExprKind::Lambda { .. } => Err(CodegenError::not_supported(
            "lambdas run on the interpreter only",
            expr.span,
        )),
        IrExprKind::StructLiteral { def_id, fields, spread, .. } => constructors::lower_named_struct_literal(
            builder, module, runtime, *def_id, fields, spread.as_deref(), current_return_ty, env, func_ids_by_def, expr.span,
        ),
        IrExprKind::PageNew { .. } => Err(CodegenError::not_supported(
            "Page<Item> responses run on the interpreter only (`corvid serve` serves them)",
            expr.span,
        )),
        IrExprKind::TableOp { op, table, args } => super::table_call::lower_table_op(
            builder, *op, table, args, expr, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::TableQuery { table, filter, order, descending, take, aggregate, nearest } => {
            super::table_call::lower_table_query(
                builder, table, filter, order.as_deref(), *descending, nearest, take, aggregate.as_ref(), expr, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        IrExprKind::MapLiteral { keys, values } if crate::native_string_map(&expr.ty) => {
            let capacity = builder.ins().iconst(I64, keys.len() as i64);
            let new = module.declare_func_in_func(runtime.map_new, builder.func);
            let Type::Map(key_ty, element) = &expr.ty else { unreachable!() };
            let owns_values = builder.ins().iconst(I64, i64::from(is_refcounted_type(element)));
            let key_kind = crate::map_support::map_key_layout(key_ty).expect("native_string_map admits only keys a map holds");
            let key_kind = builder.ins().iconst(I64, key_kind as i64);
            let call = builder.ins().call(new, &[capacity, owns_values, key_kind]);
            let map = builder.inst_results(call)[0];
            let set = module.declare_func_in_func(runtime.map_set, builder.func);
            for (key, value) in keys.iter().zip(values) {
                let key = lower_expr(builder, key, current_return_ty, env, func_ids_by_def, module, runtime)?;
                let key = map_key_slot(builder, key);
                let value = lower_expr(builder, value, current_return_ty, env, func_ids_by_def, module, runtime)?;
                builder.ins().call(set, &[map, key, value]);
            }
            Ok(map)
        }
        IrExprKind::BuiltinMethod { kind, receiver, args }
            if args.len() == 1
                && (crate::native_unwrap_or(*kind, &receiver.ty, NativeTypeQuestion::Lowering)
                    || (*kind == corvid_types::BuiltinMethodKind::OptionOkOr
                        && crate::native_ok_or(&receiver.ty, &expr.ty, NativeTypeQuestion::Lowering))) =>
        {
            let ok_or = *kind == corvid_types::BuiltinMethodKind::OptionOkOr;
            unwrap_or::lower_unwrap_or(builder, expr, receiver, &args[0], ok_or, current_return_ty, env, func_ids_by_def, module, runtime)
        }
        // `is_some` and `is_none`: null is `None` in every native layout.
        IrExprKind::BuiltinMethod { kind, receiver, .. } if crate::native_option_question(*kind, &receiver.ty, NativeTypeQuestion::Lowering) => {
            let (option, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let cond = if *kind == corvid_types::BuiltinMethodKind::OptionIsSome { IntCC::NotEqual } else { IntCC::Equal };
            let answer = builder.ins().icmp_imm(cond, option, 0);
            if !borrowed {
                emit_release(builder, module, runtime, option);
            }
            Ok(answer)
        }
        IrExprKind::BuiltinMethod { kind, receiver, .. } if crate::native_scalar_to_string(*kind) => {
            let input = lower_expr(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
            let (func, input) = match kind {
                corvid_types::BuiltinMethodKind::FloatToString => (runtime.float_to_string, input),
                corvid_types::BuiltinMethodKind::BoolToString => {
                    let widened = if builder.func.dfg.value_type(input) == I8 { builder.ins().uextend(I64, input) } else { input };
                    (runtime.bool_to_string, widened)
                }
                _ => (runtime.int_to_string, input),
            };
            let call = module.declare_func_in_func(func, builder.func);
            let call = builder.ins().call(call, &[input]);
            Ok(builder.inst_results(call)[0])
        }
        IrExprKind::BuiltinMethod { kind, receiver, args } if crate::native_number_method(*kind) => {
            use corvid_types::BuiltinMethodKind::*;
            let number = lower_expr(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
            let other = match args.first() {
                Some(arg) => Some(lower_expr(builder, arg, current_return_ty, env, func_ids_by_def, module, runtime)?),
                None => None,
            };
            let other = || other.expect("checked arity: one argument");
            let float_call = |builder: &mut FunctionBuilder, module: &mut ObjectModule, func, a, b| {
                let func = module.declare_func_in_func(func, builder.func);
                let call = builder.ins().call(func, &[a, b]);
                builder.inst_results(call)[0]
            };
            // Where a stop is written, as an overflowing `+` names it.
            let place = |builder: &mut FunctionBuilder, module: &mut ObjectModule| {
                crate::lowering::runtime_call::emit_stop_place(builder, module, runtime, expr.span)
            };
            let call = |builder: &mut FunctionBuilder, module: &mut ObjectModule, func, operands: &[ClValue]| {
                let func = module.declare_func_in_func(func, builder.func);
                let call = builder.ins().call(func, operands);
                builder.inst_results(call)[0]
            };
            Ok(match kind {
                IntAbs => {
                    let line = place(builder, module)?;
                    call(builder, module, runtime.int_abs, &[number, line])
                }
                IntPow => {
                    let line = place(builder, module)?;
                    call(builder, module, runtime.int_pow, &[number, other(), line])
                }
                FloatSqrt => {
                    let line = place(builder, module)?;
                    call(builder, module, runtime.float_sqrt, &[number, line])
                }
                IntMin => builder.ins().smin(number, other()),
                IntMax => builder.ins().smax(number, other()),
                FloatAbs => builder.ins().fabs(number),
                FloatMin => float_call(builder, module, runtime.float_min, number, other()),
                FloatMax => float_call(builder, module, runtime.float_max, number, other()),
                FloatPow => {
                    let line = place(builder, module)?;
                    call(builder, module, runtime.float_pow, &[number, other(), line])
                }
                _ => unreachable!("checked by native_number_method"),
            })
        }
        IrExprKind::BuiltinMethod { kind, receiver, .. } if crate::native_numeric_conversion(*kind) => {
            let input = lower_expr(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
            // A conversion the expansion hoisted in a library holds a Float
            // outside Int range instead of trapping (LF-3c).
            if runtime.outage_plan.holds() && expr.ty == Type::Int {
                runtime.arith_held.set(runtime.outage_checked.replace(false));
            }
            let result = overflow::convert_number(builder, module, runtime, *kind, input, expr.span);
            runtime.arith_held.set(false);
            result
        }
        // A map's own methods. `to_json` is the encoder's, which writes a
        // map as it writes one inside a record.
        IrExprKind::BuiltinMethod { kind, receiver, .. }
            if crate::native_string_map(&receiver.ty) && *kind != corvid_types::BuiltinMethodKind::JsonEncode =>
        {
            use corvid_types::BuiltinMethodKind::*;
            let (map, borrowed) = lower_container_maybe_borrowed(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
            let value = match kind {
                MapLength => {
                    let entries = builder.ins().load(I64, MemFlags::trusted(), map, 0);
                    builder.ins().load(I64, MemFlags::trusted(), entries, 0)
                }
                MapKeys | MapValues => {
                    let Type::List(element) = &expr.ty else { unreachable!() };
                    let info = runtime.list_typeinfos.get(element.as_ref()).ok_or_else(|| CodegenError::cranelift("missing map snapshot list typeinfo", expr.span))?;
                    let global = module.declare_data_in_func(*info, builder.func);
                    let addr = builder.ins().symbol_value(I64, global);
                    let values = builder.ins().iconst(I64, i64::from(*kind == MapValues));
                    let snapshot = module.declare_func_in_func(runtime.map_snapshot, builder.func);
                    let call = builder.ins().call(snapshot, &[map, values, addr]);
                    builder.inst_results(call)[0]
                }
                _ => {
                    return Err(CodegenError::not_supported(
                        format!(
                            "`{}` on `{}` in native code",
                            corvid_types::builtin_methods::builtin_method_name(&receiver.ty, *kind).unwrap_or("this builtin method"),
                            receiver.ty.display_name()
                        ),
                        expr.span,
                    ))
                }
            };
            if !borrowed { emit_release(builder, module, runtime, map); }
            Ok(value)
        }
        IrExprKind::MapLiteral { .. } => Err(CodegenError::not_supported(
            crate::native_map_refusal(&expr.ty, &|ty| ty.display_name()),
            expr.span,
        )),
        // `list.slice(start, end)`: a new list; the runtime clamps the
        // bounds as the interpreter does, so it never fails.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListSlice, receiver, args }
            if args.len() == 2 && crate::native_list_slice(&receiver.ty) =>
        {
            let Type::List(element) = &receiver.ty else { unreachable!() };
            let (list, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            if !borrowed {
                runtime.return_temporaries.borrow_mut().push(list);
            }
            let start = lower_expr(builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime)?;
            let end = lower_expr(builder, &args[1], current_return_ty, env, func_ids_by_def, module, runtime)?;
            if !borrowed {
                runtime.return_temporaries.borrow_mut().pop();
            }
            let info = runtime
                .list_typeinfos
                .get(element.as_ref())
                .ok_or_else(|| CodegenError::cranelift("missing list typeinfo for `slice`", expr.span))?;
            let data = module.declare_data_in_func(*info, builder.func);
            let info = builder.ins().symbol_value(I64, data);
            let slice = module.declare_func_in_func(runtime.list_slice, builder.func);
            let call = builder.ins().call(slice, &[list, start, end, info]);
            let result = builder.inst_results(call)[0];
            if !borrowed {
                emit_release(builder, module, runtime, list);
            }
            Ok(result)
        }
        // `range(start, end)`: a new list of the whole numbers between.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::RangeIntList, receiver, args } if args.len() == 1 => {
            let start = lower_expr(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
            let end = lower_expr(builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime)?;
            let info = runtime
                .list_typeinfos
                .get(&Type::Int)
                .ok_or_else(|| CodegenError::cranelift("missing list typeinfo for `range`", expr.span))?;
            // Refused before it is built when no list can hold it.
            let line = crate::lowering::runtime_call::emit_stop_place(builder, module, runtime, expr.span)?;
            let length = module.declare_func_in_func(runtime.range_length, builder.func);
            builder.ins().call(length, &[start, end, line]);
            let data = module.declare_data_in_func(*info, builder.func);
            let info = builder.ins().symbol_value(I64, data);
            let range = module.declare_func_in_func(runtime.list_range, builder.func);
            let call = builder.ins().call(range, &[start, end, info, line]);
            Ok(builder.inst_results(call)[0])
        }
        // `list.reverse()`: the list's slots change places where it is.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListReverse, receiver, args }
            if args.is_empty() && crate::native_list_slice(&receiver.ty) =>
        {
            let (list, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let reverse = module.declare_func_in_func(runtime.list_reverse, builder.func);
            builder.ins().call(reverse, &[list]);
            if !borrowed {
                emit_release(builder, module, runtime, list);
            }
            Ok(builder.ins().iconst(I64, 0))
        }
        // `list.sort()`: the list's slots put in order where it is, by the
        // order the interpreter sorts by.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListSort, receiver, args }
            if args.is_empty() && crate::native_list_sort(&receiver.ty).is_some() =>
        {
            let order = crate::native_list_sort(&receiver.ty).expect("checked by the guard");
            let (list, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let kind = builder.ins().iconst(I64, order as i64);
            let sort = module.declare_func_in_func(runtime.list_sort, builder.func);
            builder.ins().call(sort, &[list, kind]);
            if !borrowed {
                emit_release(builder, module, runtime, list);
            }
            Ok(builder.ins().iconst(I64, 0))
        }
        // The end of `filter`'s loop: its copy cut to what it kept
        // (`list_transform_loop`). No program names it.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListTruncate, receiver, args }
            if args.len() == 1 && crate::native_list_slice(&receiver.ty) =>
        {
            let Type::List(element) = &receiver.ty else { unreachable!() };
            let (list, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let length = lower_expr(builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime)?;
            let info = runtime
                .list_typeinfos
                .get(element.as_ref())
                .ok_or_else(|| CodegenError::cranelift("missing list typeinfo for a list cut to length", expr.span))?;
            let data = module.declare_data_in_func(*info, builder.func);
            let info = builder.ins().symbol_value(I64, data);
            let truncate = module.declare_func_in_func(runtime.list_truncate, builder.func);
            builder.ins().call(truncate, &[list, length, info]);
            if !borrowed {
                emit_release(builder, module, runtime, list);
            }
            Ok(builder.ins().iconst(I64, 0))
        }
        IrExprKind::BuiltinMethod { kind: kind @ (corvid_types::BuiltinMethodKind::ListFirst | corvid_types::BuiltinMethodKind::ListLast), receiver, .. } => {
            let Type::Option(element) = &expr.ty else { unreachable!() };
            if !is_native_option_type(&expr.ty) {
                return Err(CodegenError::not_supported("first or last with this element type", expr.span));
            }
            let (list, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let length = builder.ins().load(I64, MemFlags::trusted(), list, 0);
            let present = builder.create_block();
            let join = builder.create_block();
            let output = builder.append_block_param(join, I64);
            let none = builder.ins().iconst(I64, 0);
            builder.ins().brif(length, present, &[], join, &[none.into()]);
            builder.switch_to_block(present);
            builder.seal_block(present);
            // The descriptor owns a growable buffer of eight-byte slots.
            let slots = builder.ins().load(I64, MemFlags::trusted(), list, 8);
            let ty = cl_type_for(element, expr.span)?;
            let slot = if *kind == corvid_types::BuiltinMethodKind::ListLast {
                let index = builder.ins().iadd_imm(length, -1);
                let offset = builder.ins().imul_imm(index, 8);
                builder.ins().iadd(slots, offset)
            } else {
                slots
            };
            let item = builder.ins().load(ty, MemFlags::trusted(), slot, 0);
            if is_refcounted_type(element) {
                emit_retain(builder, module, runtime, item);
            }
            let some = if option_uses_wrapper(&expr.ty) {
                emit_option_wrapper_value(builder, module, runtime, &expr.ty, item, element, expr.span)?
            } else {
                item
            };
            builder.ins().jump(join, &[some.into()]);
            builder.switch_to_block(join);
            builder.seal_block(join);
            if !borrowed {
                emit_release(builder, module, runtime, list);
            }
            Ok(output)
        }
        IrExprKind::BuiltinMethod { kind, receiver, args } if crate::is_native_time_method(*kind) => {
            let method = crate::time_methods::native_time_method(*kind).expect("checked by the guard");
            scalar_call::lower_scalar_method(
                builder, expr, method,
                |operation| runtime.time_operations.get(&operation).copied(),
                crate::time_methods::TimeOperation::is_parse,
                receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        IrExprKind::BuiltinMethod { kind, receiver, args } if crate::is_native_currency_method(*kind) => {
            let method = crate::currency_methods::native_currency_method(*kind).expect("checked by the guard");
            scalar_call::lower_scalar_method(
                builder, expr, method,
                |operation| runtime.currency_operations.get(&operation).copied(),
                crate::currency_methods::CurrencyOperation::is_parse,
                receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        // Native dispatch N4 — a `Response` is a record (see
        // `response_record`): `status()` and `body()` are field reads,
        // lowered as one so they own and release exactly as a field
        // read does, and `header(name)` asks the runtime.
        IrExprKind::BuiltinMethod {
            kind: kind @ (corvid_types::BuiltinMethodKind::ResponseStatus | corvid_types::BuiltinMethodKind::ResponseBody),
            receiver,
            ..
        } => {
            let field = if *kind == corvid_types::BuiltinMethodKind::ResponseStatus { "status" } else { "body" };
            let read = IrExpr {
                kind: IrExprKind::FieldAccess { target: receiver.clone(), field: field.to_string() },
                ty: expr.ty.clone(),
                span: expr.span,
            };
            lower_expr(builder, &read, current_return_ty, env, func_ids_by_def, module, runtime)
        }
        // An `Upload` is a record (see `upload_record`): its name, type
        // and size are field reads, lowered as one so they own and release
        // exactly as a field read does.
        IrExprKind::BuiltinMethod {
            kind:
                kind @ (corvid_types::BuiltinMethodKind::UploadFilename
                | corvid_types::BuiltinMethodKind::UploadContentType
                | corvid_types::BuiltinMethodKind::UploadSize),
            receiver,
            ..
        } => {
            let [filename, content_type, size, _] = corvid_types::UPLOAD_FIELDS;
            let field = match kind {
                corvid_types::BuiltinMethodKind::UploadFilename => filename,
                corvid_types::BuiltinMethodKind::UploadContentType => content_type,
                _ => size,
            };
            let read = IrExpr {
                kind: IrExprKind::FieldAccess { target: receiver.clone(), field: field.to_string() },
                ty: expr.ty.clone(),
                span: expr.span,
            };
            lower_expr(builder, &read, current_return_ty, env, func_ids_by_def, module, runtime)
        }
        // `bytes()` and `text()` ask the runtime for the content, which
        // reads a file held on disk only when it is asked for.
        IrExprKind::BuiltinMethod {
            kind: kind @ (corvid_types::BuiltinMethodKind::UploadText | corvid_types::BuiltinMethodKind::UploadBytes),
            receiver,
            ..
        } => {
            let (offset, _) = record_field(runtime, &receiver.ty, corvid_types::UPLOAD_FIELDS[3], expr.span)?;
            let (record, record_borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            // Borrowed from the record, which outlives the call.
            let content = builder.ins().load(I64, MemFlags::trusted(), record, offset);
            let read = if matches!(kind, corvid_types::BuiltinMethodKind::UploadText) { runtime.upload_text } else { runtime.upload_bytes };
            let decode = module.declare_func_in_func(read, builder.func);
            let call = builder.ins().call(decode, &[content]);
            let text = builder.inst_results(call)[0];
            if !record_borrowed {
                emit_release(builder, module, runtime, record);
            }
            Ok(text)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ResponseHeader, receiver, args } => {
            let (offset, _) = record_field(runtime, &receiver.ty, "headers", expr.span)?;
            let (record, record_borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let headers = builder.ins().load(I64, MemFlags::trusted(), record, offset);
            let (name, name_borrowed) = lower_container_maybe_borrowed(
                builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let lookup = module.declare_func_in_func(runtime.response_header, builder.func);
            let call = builder.ins().call(lookup, &[headers, name]);
            let found = builder.inst_results(call)[0];
            if !name_borrowed {
                emit_release(builder, module, runtime, name);
            }
            if !record_borrowed {
                emit_release(builder, module, runtime, record);
            }
            Ok(found)
        }
        // Native local models NL-1 — `Tensor.float32(values, shape)` and
        // the other constructors, `shape()` and `to_list()`: the runtime
        // builds and reads the tensor by the interpreter's rules, and stops
        // the program with the interpreter's message when they are broken.
        IrExprKind::BuiltinMethod { kind, receiver, args } if crate::tensor_methods::is_native_tensor_method(*kind) => {
            use crate::tensor_methods::TensorOperation;
            let operation = |operation: TensorOperation| {
                runtime.tensor_operations.get(&operation).copied().ok_or_else(|| {
                    CodegenError::cranelift(format!("the tensor operation {operation:?} was not declared"), expr.span)
                })
            };
            let (subject, subject_borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let result = if let Some(element) = kind.tensor_constructor_element() {
                let (shape, shape_borrowed) = lower_container_maybe_borrowed(
                    builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                let code = builder.ins().iconst(I64, crate::tensor_methods::element_code(element));
                let func = module.declare_func_in_func(operation(TensorOperation::New)?, builder.func);
                let call = builder.ins().call(func, &[code, subject, shape]);
                let result = builder.inst_results(call)[0];
                if !shape_borrowed {
                    emit_release(builder, module, runtime, shape);
                }
                result
            } else {
                let Type::List(item) = &expr.ty else {
                    return Err(CodegenError::cranelift(format!("`{kind:?}` must return a list"), expr.span));
                };
                let capacity = builder.ins().iconst(I64, 0);
                let list = allocate_slots(builder, module, runtime, item, capacity, expr.span)?;
                let op = match kind {
                    corvid_types::BuiltinMethodKind::TensorShape => TensorOperation::Shape,
                    _ => TensorOperation::ToList,
                };
                let func = module.declare_func_in_func(operation(op)?, builder.func);
                let call = builder.ins().call(func, &[subject, list]);
                builder.inst_results(call)[0]
            };
            if !subject_borrowed {
                emit_release(builder, module, runtime, subject);
            }
            Ok(result)
        }
        IrExprKind::BuiltinMethod { kind, receiver, args } if crate::is_native_bytes_method(*kind) => {
            // An HMAC keyed by a `Secret` calls the entry point that opens
            // the runtime's secret object (N3b).
            let keyed_by_secret = args.iter().any(|arg| matches!(crate::text_scalar::scalar_of(&arg.ty), Type::Secret));
            let method = match crate::bytes_methods::native_bytes_method(*kind).expect("checked by the guard") {
                crate::text_scalar::NativeScalarMethod::Call(operation) if keyed_by_secret => {
                    crate::text_scalar::NativeScalarMethod::Call(operation.keyed_by_secret())
                }
                other => other,
            };
            scalar_call::lower_scalar_method(
                builder, expr, method,
                |operation| runtime.bytes_operations.get(&operation).copied(),
                crate::bytes_methods::BytesOperation::is_parse,
                receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        IrExprKind::BuiltinMethod { kind, receiver, args } if crate::is_native_decimal_method(*kind) => {
            let method = crate::decimal_methods::native_decimal_method(*kind).expect("checked by the guard");
            decimal::lower_decimal_method(
                builder, expr, method, receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        // `find_regex` and `find_all_regex`: the runtime runs the match and
        // builds the `Option<RegexMatch>` or `List<RegexMatch>` from the
        // decode plan of the result type (`RegexMatch` is a record here,
        // see `regex_match_record`).
        IrExprKind::BuiltinMethod {
            kind: kind @ (corvid_types::BuiltinMethodKind::StringFindRegex | corvid_types::BuiltinMethodKind::StringFindAllRegex),
            receiver,
            args,
        } => {
            let (text, text_borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let (pattern, pattern_borrowed) = lower_container_maybe_borrowed(
                builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let method = runtime
                .text_methods
                .iter()
                .find(|(declared, _)| declared == kind)
                .map(|(_, id)| *id)
                .ok_or_else(|| CodegenError::cranelift(format!("text method {kind:?} was not declared"), expr.span))?;
            let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, &expr.ty, expr.span)?;
            let plan = module.declare_data_in_func(plan, builder.func);
            let plan = builder.ins().symbol_value(I64, plan);
            let plan_len = builder.ins().iconst(I64, plan_len);
            let table = module.declare_data_in_func(table, builder.func);
            let table = builder.ins().symbol_value(I64, table);
            let func = module.declare_func_in_func(method, builder.func);
            let call = builder.ins().call(func, &[text, pattern, plan, plan_len, table]);
            let value = builder.inst_results(call)[0];
            if !pattern_borrowed {
                emit_release(builder, module, runtime, pattern);
            }
            if !text_borrowed {
                emit_release(builder, module, runtime, text);
            }
            Ok(value)
        }
        // `text.chunks(size)`: the runtime cuts the text and builds the
        // `List<TextChunk>` from the decode plan of the result type
        // (`TextChunk` is a record here, see `text_chunk_record`).
        IrExprKind::BuiltinMethod { kind: kind @ corvid_types::BuiltinMethodKind::StringChunks, receiver, args } => {
            let (text, text_borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let size = lower_expr(builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime)?;
            let method = runtime
                .text_methods
                .iter()
                .find(|(declared, _)| declared == kind)
                .map(|(_, id)| *id)
                .ok_or_else(|| CodegenError::cranelift(format!("text method {kind:?} was not declared"), expr.span))?;
            let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, &expr.ty, expr.span)?;
            let plan = module.declare_data_in_func(plan, builder.func);
            let plan = builder.ins().symbol_value(I64, plan);
            let plan_len = builder.ins().iconst(I64, plan_len);
            let table = module.declare_data_in_func(table, builder.func);
            let table = builder.ins().symbol_value(I64, table);
            let func = module.declare_func_in_func(method, builder.func);
            let call = builder.ins().call(func, &[text, size, plan, plan_len, table]);
            let value = builder.inst_results(call)[0];
            if !text_borrowed {
                emit_release(builder, module, runtime, text);
            }
            Ok(value)
        }
        IrExprKind::BuiltinMethod { kind, receiver, .. }
            if crate::native_text_method(*kind) && !crate::text_methods::native_regex_method(*kind) => {
            // B03 encoders and decoders: one runtime call into
            // `corvid-text`. A decoder fills a `Result<String, String>`
            // the way `parse_int` fills its Result.
            let (text, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let method = runtime
                .text_methods
                .iter()
                .find(|(declared, _)| declared == kind)
                .map(|(_, id)| *id)
                .ok_or_else(|| CodegenError::cranelift(format!("text method {kind:?} was not declared"), expr.span))?;
            let func = module.declare_func_in_func(method, builder.func);
            let value = if kind.is_text_decoder() {
                let placeholder = builder.ins().iconst(I64, 0);
                let result = emit_result_wrapper_value(
                    builder, module, runtime, &expr.ty, placeholder, &Type::String, RESULT_TAG_OK, expr.span,
                )?;
                let slot = builder.ins().iadd_imm(result, i64::from(RESULT_PAYLOAD_OFFSET));
                let call = builder.ins().call(func, &[text, slot]);
                let tag = builder.inst_results(call)[0];
                builder.ins().store(MemFlags::trusted(), tag, result, RESULT_TAG_OFFSET);
                result
            } else {
                let call = builder.ins().call(func, &[text]);
                builder.inst_results(call)[0]
            };
            if !borrowed {
                emit_release(builder, module, runtime, text);
            }
            Ok(value)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListContains, receiver, args }
            if args.len() == 1 => {
            super::equality::lower_list_contains(builder, receiver, &args[0], current_return_ty, env, func_ids_by_def, module, runtime, expr.span)
        }
        IrExprKind::BuiltinMethod { kind, receiver, args }
            if crate::native_string_method(*kind) || crate::text_methods::native_regex_method(*kind)
                || crate::native_string_list_join(*kind, &receiver.ty) => {
            use corvid_types::BuiltinMethodKind::*;
            let outer_temporaries = runtime.return_temporaries.borrow().len();
            let (text, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            if !borrowed {
                runtime.return_temporaries.borrow_mut().push(text);
            }
            let mut operands = vec![text];
            for arg in args {
                let (value, borrowed) = lower_container_maybe_borrowed(
                    builder, arg, current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                if !borrowed && is_refcounted_type(&arg.ty) {
                    runtime.return_temporaries.borrow_mut().push(value);
                }
                operands.push(value);
            }
            let splits = matches!(kind, StringSplit | StringSplitRegex);
            if splits {
                let capacity = builder.ins().iconst(I64, 0);
                operands.push(allocate_slots(builder, module, runtime, &Type::String, capacity, expr.span)?);
            }
            // B03 regex methods share this argument handling; their
            // runtime entry points come from the text-method table.
            let regex_method = runtime.text_methods.iter().find(|(declared, _)| declared == kind).map(|(_, id)| *id);
            let method = match kind {
                _ if crate::text_methods::native_regex_method(*kind) => regex_method.ok_or_else(|| {
                    CodegenError::cranelift(format!("regex method {kind:?} was not declared"), expr.span)
                })?,
                StringLength => runtime.string_char_len,
                StringSubstring => runtime.string_substring,
                StringToUpper => runtime.string_to_upper,
                StringToLower => runtime.string_to_lower,
                StringTrim => runtime.string_trim,
                StringContains => runtime.string_contains,
                StringStartsWith => runtime.string_starts_with,
                StringEndsWith => runtime.string_ends_with,
                StringReplace => runtime.string_replace,
                StringSplit => runtime.string_split,
                // The receiver is the list; the call borrows it and its
                // separator as a string method borrows its operands.
                ListJoin => runtime.list_join_strings,
                _ => unreachable!(),
            };
            let func = module.declare_func_in_func(method, builder.func);
            let call = builder.ins().call(func, &operands);
            let result = builder.inst_results(call)[0];
            for value in runtime.return_temporaries.borrow_mut().drain(outer_temporaries..).rev() {
                emit_release(builder, module, runtime, value);
            }
            if splits {
                builder.ins().trapz(result, clir::TrapCode::unwrap_user(2));
            }
            Ok(result)
        }
        IrExprKind::BuiltinMethod {
            kind: kind @ (corvid_types::BuiltinMethodKind::ListLength
                | corvid_types::BuiltinMethodKind::ResultIsOk
                | corvid_types::BuiltinMethodKind::ResultIsErr),
            receiver, ..
        } => {
            use corvid_types::BuiltinMethodKind::*;
            let (container, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let value = match kind {
                ListLength => builder.ins().load(I64, MemFlags::trusted(), container, 0),
                _ => {
                    let tag = builder.ins().load(I64, MemFlags::trusted(), container, RESULT_TAG_OFFSET);
                    let expected = if *kind == ResultIsOk { RESULT_TAG_OK } else { RESULT_TAG_ERR };
                    builder.ins().icmp_imm(IntCC::Equal, tag, expected)
                }
            };
            if !borrowed {
                emit_release(builder, module, runtime, container);
            }
            Ok(value)
        }
        // `parse_int` and `parse_float`: a `Result` whose slot the runtime
        // fills with the number or the error, answering its tag.
        IrExprKind::BuiltinMethod {
            kind: kind @ (corvid_types::BuiltinMethodKind::StringParseInt | corvid_types::BuiltinMethodKind::StringParseFloat),
            receiver,
            ..
        } => {
            let (text, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let zero = builder.ins().iconst(I64, 0);
            let result = emit_result_wrapper_value(
                builder, module, runtime, &expr.ty, zero, &Type::Int, RESULT_TAG_OK, expr.span,
            )?;
            let slot = builder.ins().iadd_imm(result, i64::from(RESULT_PAYLOAD_OFFSET));
            let parser = if *kind == corvid_types::BuiltinMethodKind::StringParseFloat {
                runtime.string_parse_float
            } else {
                runtime.string_parse_int
            };
            let parse = module.declare_func_in_func(parser, builder.func);
            let call = builder.ins().call(parse, &[text, slot]);
            let tag = builder.inst_results(call)[0];
            builder.ins().store(MemFlags::trusted(), tag, result, RESULT_TAG_OFFSET);
            if !borrowed {
                emit_release(builder, module, runtime, text);
            }
            Ok(result)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListAppend, receiver, args } => {
            let item = &args[0];
            if !crate::native_list_append(&receiver.ty, &item.ty) {
                return Err(CodegenError::not_supported("append with this element type", expr.span));
            }
            let (list, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let mut slot = lower_expr(builder, item, current_return_ty, env, func_ids_by_def, module, runtime)?;
            if matches!(&receiver.ty, Type::List(t) if **t == Type::Float) && item.ty == Type::Int {
                slot = builder.ins().fcvt_from_sint(F64, slot);
            }
            slot = match builder.func.dfg.value_type(slot) {
                I8 => builder.ins().uextend(I64, slot),
                F64 => builder.ins().bitcast(I64, MemFlags::new(), slot),
                _ => slot,
            };
            emit_list_append(builder, module, runtime, list, slot);
            if !borrowed {
                emit_release(builder, module, runtime, list);
            }
            Ok(builder.ins().iconst(I64, 0))
        }
        IrExprKind::BuiltinMethod {
            kind: kind @ (corvid_types::BuiltinMethodKind::JsonDecode | corvid_types::BuiltinMethodKind::JsonDecodeStrict),
            receiver,
            ..
        } => {
            let (text, borrowed) = lower_container_maybe_borrowed(
                builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let strict = *kind == corvid_types::BuiltinMethodKind::JsonDecodeStrict;
            let result = lower_json_decode(builder, module, runtime, expr, text, strict)?;
            if !borrowed {
                emit_release(builder, module, runtime, text);
            }
            Ok(result)
        }
        IrExprKind::BuiltinMethod { kind, receiver, args } if form::is_native_form_builtin(*kind) => form::lower_form_builtin(
            builder, expr, *kind, receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::JsonEncode, receiver, .. } => {
            if is_refcounted_type(&receiver.ty) {
                let (value, borrowed) = lower_container_maybe_borrowed(
                    builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                let text = lower_to_json(builder, module, runtime, &receiver.ty, value, expr.span)?;
                if !borrowed {
                    emit_release(builder, module, runtime, value);
                }
                Ok(text)
            } else {
                let value = lower_expr(builder, receiver, current_return_ty, env, func_ids_by_def, module, runtime)?;
                lower_to_json(builder, module, runtime, &receiver.ty, value, expr.span)
            }
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::RuleCheck, receiver, args } => rule_check::lower_rule_check(
            builder, expr, receiver, args, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::BuiltinMethod { kind, receiver, .. } => Err(CodegenError::not_supported(
            format!(
                "`{}` on `{}` in native code",
                corvid_types::builtin_methods::builtin_method_name(&receiver.ty, *kind).unwrap_or("this builtin method"),
                receiver.ty.display_name()
            ),
            expr.span,
        )),
        IrExprKind::Literal(IrLiteral::Int(n)) => Ok(builder.ins().iconst(I64, *n)),
        IrExprKind::Literal(IrLiteral::Bool(b)) => {
            Ok(builder.ins().iconst(I8, if *b { 1 } else { 0 }))
        }
        IrExprKind::Literal(IrLiteral::Float(n)) => Ok(builder.ins().f64const(*n)),
        // B06 — a native zone, currency or locale is its canonical
        // text: the IANA name, the ISO 4217 code, the BCP 47 tag.
        // B06 — a native `Duration` is its canonical ISO 8601 text.
        IrExprKind::Literal(IrLiteral::Duration(duration)) => {
            lower_string_literal(builder, module, runtime, &duration.to_string(), expr.span)
        }
        IrExprKind::Literal(IrLiteral::TimeZone(zone)) => {
            lower_string_literal(builder, module, runtime, &zone.to_string(), expr.span)
        }
        IrExprKind::Literal(IrLiteral::Currency(currency)) => {
            lower_string_literal(builder, module, runtime, &currency.to_string(), expr.span)
        }
        IrExprKind::Literal(IrLiteral::Locale(locale)) => {
            lower_string_literal(builder, module, runtime, &locale.to_string(), expr.span)
        }
        // B06 — a native `Decimal` is its canonical text, the digits the
        // literal was written with (`2.50`).
        IrExprKind::Literal(IrLiteral::Decimal(d)) => {
            lower_string_literal(builder, module, runtime, &d.to_string(), expr.span)
        }
        IrExprKind::Literal(IrLiteral::String(s)) => {
            lower_string_literal(builder, module, runtime, s, expr.span)
        }
        IrExprKind::Literal(IrLiteral::Nothing) => Err(CodegenError::not_supported(
            "`nothing` literal is not supported yet",
            expr.span,
        )),
        IrExprKind::Local { local_id, name } => {
            let (var, _ty) = env.get(local_id).ok_or_else(|| {
                CodegenError::cranelift(
                    format!("no variable for local `{name}` — compiler bug"),
                    expr.span,
                )
            })?;
            let v = builder.use_var(*var);
            // Three-state ownership: `use_var` produces a Borrowed
            // reference. Convert to Owned by retaining so the caller
            // (bind / return / call-arg / discard) can dispose of it
            // uniformly. For non-refcounted types this is a no-op.
            //
            // Under the .6d unified pass, we rely on the pass's Dup
            // insertion at non-last consuming uses instead of
            // retaining on every read — the last use of a local
            // consumes the existing +1 directly.
            if runtime.in_match_operand.get() && is_refcounted_type(&expr.ty) {
                emit_retain(builder, module, runtime, v);
            }
            Ok(v)
        }
        IrExprKind::Decl { .. } => Err(CodegenError::not_supported(
            "declaration reference (imports/functions as values)",
            expr.span,
        )),
        IrExprKind::BinOp { op, left, right } | IrExprKind::WrappingBinOp { op, left, right }
            if crate::requires_grounded_string_concat(*op, &left.ty, &right.ty) => {
                let (l, borrowed_l) = lower_string_operand_maybe_borrowed(
                    builder, left, current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                if !borrowed_l {
                    runtime.return_temporaries.borrow_mut().push(l);
                }
                let (r, borrowed_r) = lower_string_operand_maybe_borrowed(
                    builder, right, current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                if !borrowed_l {
                    runtime.return_temporaries.borrow_mut().pop();
                }
                let mask = i64::from(matches!(left.ty, Type::Grounded(_)))
                    | (i64::from(matches!(right.ty, Type::Grounded(_))) << 1);
                let mask = builder.ins().iconst(clir::types::I8, mask);
                let callee = module.declare_func_in_func(runtime.grounded_string_concat, builder.func);
                let call = builder.ins().call(callee, &[l, r, mask]);
                let result = builder.inst_results(call)[0];
                if !borrowed_l {
                    emit_release(builder, module, runtime, l);
                }
                if !borrowed_r {
                    emit_release(builder, module, runtime, r);
                }
                builder.ins().trapz(result, clir::TrapCode::unwrap_user(3));
                Ok(result)
            }
        // `left + right` on lists: a new list of left's entries, then
        // right's. Without this arm a list `+` fell through to integer
        // addition of the two pointers.
        IrExprKind::BinOp { op: BinaryOp::Add, left, right } | IrExprKind::WrappingBinOp { op: BinaryOp::Add, left, right }
            if matches!(&expr.ty, Type::List(_)) =>
        {
            let Type::List(elem_ty) = &expr.ty else { unreachable!() };
            let l = lower_expr(builder, left, current_return_ty, env, func_ids_by_def, module, runtime)?;
            runtime.return_temporaries.borrow_mut().push(l);
            let r = lower_expr(builder, right, current_return_ty, env, func_ids_by_def, module, runtime)?;
            runtime.return_temporaries.borrow_mut().pop();
            let info = runtime
                .list_typeinfos
                .get(elem_ty.as_ref())
                .ok_or_else(|| CodegenError::cranelift("missing list typeinfo for `+`", expr.span))?;
            let data = module.declare_data_in_func(*info, builder.func);
            let info = builder.ins().symbol_value(I64, data);
            let concat = module.declare_func_in_func(runtime.list_concat, builder.func);
            let call = builder.ins().call(concat, &[l, r, info]);
            let result = builder.inst_results(call)[0];
            // The operands are consumed, as every binop consumes its
            // refcounted operands; the result holds its own references.
            emit_release(builder, module, runtime, l);
            emit_release(builder, module, runtime, r);
            Ok(result)
        }
        // Native dispatch N3 — `==` and `!=` on secrets are the runtime's
        // constant-time comparison; the checker refuses every other
        // operator on a secret.
        IrExprKind::BinOp { op, left, right }
            if matches!(op, BinaryOp::Eq | BinaryOp::NotEq)
                && matches!(crate::text_scalar::scalar_of(&left.ty), Type::Secret) =>
        {
            scalar_call::lower_scalar_binop(
                builder,
                runtime.secret_eq,
                crate::text_scalar::ScalarBinary { operation: (), swapped: false, reading: crate::text_scalar::BinaryReading::Equality },
                *op, left, right, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        // std:db — `==` and `!=` on two handles ask the runtime whether they
        // hold one connection, on two JSON values whether their JSON is
        // equal, and on two JSON builders whether they are one builder, as
        // the interpreter compares each.
        IrExprKind::BinOp { op, left, right }
            if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) && matches!(left.ty, Type::DbHandle | Type::JsonValue | Type::JsonBuilder) =>
        {
            scalar_call::lower_scalar_binop(
                builder,
                match left.ty {
                    Type::DbHandle => runtime.db_handle_eq,
                    Type::JsonValue => runtime.json_value_eq,
                    _ => runtime.json_builder_eq,
                },
                crate::text_scalar::ScalarBinary { operation: (), swapped: false, reading: crate::text_scalar::BinaryReading::Equality },
                *op, left, right, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        // B06, B04 — time, currency, locale and `Bytes` operators are
        // runtime calls; `@wrapping` does not apply to them, and `==` on
        // `Bytes` is the runtime's constant-time comparison.
        IrExprKind::BinOp { op, left, right } | IrExprKind::WrappingBinOp { op, left, right }
            if crate::time_methods::has_time_operand(&left.ty, &right.ty)
                || crate::currency_methods::has_currency_operand(&left.ty, &right.ty)
                || crate::bytes_methods::has_bytes_operand(&left.ty, &right.ty) => scalar_call::lower_text_scalar_binop(
                builder, *op, left, right, expr.span, current_return_ty, env, func_ids_by_def, module, runtime,
            ),
        // B06 — `@wrapping` does not apply to decimals; both forms are checked.
        IrExprKind::BinOp { op, left, right } | IrExprKind::WrappingBinOp { op, left, right }
            if crate::decimal_methods::is_decimal_binary(*op, &left.ty, &right.ty) => decimal::lower_decimal_binop(
                builder, *op, left, right, expr.span, current_return_ty, env, func_ids_by_def, module, runtime,
            ),
        IrExprKind::BinOp { op, left, right } | IrExprKind::WrappingBinOp { op, left, right }
            if uses_structural_equality(*op, &left.ty) => super::equality::lower_comparison(
                builder, *op, left, right, current_return_ty, env, func_ids_by_def, module, runtime, expr.span,
            ),
        IrExprKind::BinOp { op, left, right } => {
            if matches!(op, BinaryOp::And | BinaryOp::Or) {
                return lower_short_circuit(
                    builder,
                    *op,
                    left,
                    right,
                    current_return_ty,
                    env,
                    func_ids_by_def,
                    module,
                    runtime,
                );
            }
            // String operands route through the String runtime helpers
            // and have their own ownership semantics (release inputs
            // after the helper call). Dispatch here so we have access
            // to the IR type information.
            //
            // Borrow-at-use-site peephole for
            // consuming string BinOps. If an operand is a bare
            // `IrExprKind::Local` of a refcounted String, we lower
            // the Local WITHOUT emitting the ownership-conversion
            // retain, and correspondingly skip the post-op release.
            // The comparison/concat runtime helpers only read their
            // inputs (they don't mutate the operand's refcount or
            // store the pointer), so reading the Variable directly
            // is semantically equivalent to retain-then-release with
            // zero observable refcount net effect. The Local's
            // binding remains Live in its scope, governed by the
            // scope-exit release that's already in place.
            //
            // Non-bare-Local operands (literals, nested expressions,
            // call results) still produce an Owned +1 and are
            // released by the helper as before — the original
            // ownership contract.
            if matches!(&left.ty, Type::String) && matches!(&right.ty, Type::String) {
                let (l, l_borrowed) =
                    lower_string_operand_maybe_borrowed(builder, left, current_return_ty, env, func_ids_by_def, module, runtime)?;
                let (r, r_borrowed) =
                    lower_string_operand_maybe_borrowed(builder, right, current_return_ty, env, func_ids_by_def, module, runtime)?;
                return lower_string_binop_with_ownership(
                    builder, *op, l, r, l_borrowed, r_borrowed, expr.span, module, runtime,
                );
            }
            // Integer and float arithmetic is all that reaches here; any
            // other operand type has its own arm above. Refuse one that
            // does not, rather than doing integer arithmetic on its
            // representation (a list `+` once added two pointers).
            if matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod) {
                for operand in [left, right] {
                    let plain = match &operand.ty {
                        Type::Tainted(inner) | Type::Uncertain(inner) | Type::Grounded(inner) => inner.as_ref(),
                        other => other,
                    };
                    if !matches!(plain, Type::Int | Type::Float | Type::Unknown) {
                        return Err(CodegenError::not_supported(
                            format!("the `{op:?}` operator on `{}` in native code", operand.ty.display_name()),
                            expr.span,
                        ));
                    }
                }
            }
            // A pure tree of `Float` arithmetic tests its answers once, at
            // its root, not after each operation (float arithmetic stops
            // on NaN or an infinity). Not in a library, where each
            // operation is hoisted and held on its own.
            let root = !runtime.outage_plan.holds()
                && runtime.float_tree_sum.borrow().is_none()
                && pure_float_tree(expr);
            if root {
                *runtime.float_tree_sum.borrow_mut() = Some(None);
            }
            let lowered = (|| {
                let l = lower_expr(builder, left, current_return_ty, env, func_ids_by_def, module, runtime)?;
                let r = lower_expr(builder, right, current_return_ty, env, func_ids_by_def, module, runtime)?;
                // An `Int` or `Float` operation the expansion hoisted in a
                // library holds its failure instead of trapping (library
                // failures LF-3).
                if runtime.outage_plan.holds() && matches!(expr.ty, Type::Int | Type::Float) {
                    runtime.arith_held.set(runtime.outage_checked.replace(false));
                }
                let result = lower_binop_strict(builder, *op, l, r, expr.span, module, runtime)?;
                runtime.arith_held.set(false);
                Ok::<_, CodegenError>((l, r, result))
            })();
            if root {
                let sum = runtime.float_tree_sum.borrow_mut().take().flatten();
                if let (Ok(_), Some(sum)) = (&lowered, sum) {
                    lower_float_tree_test(builder, expr, sum, current_return_ty, env, func_ids_by_def, module, runtime)?;
                }
            }
            let (l, r, result) = lowered?;
            if is_refcounted_type(&left.ty) {
                emit_release(builder, module, runtime, l);
            }
            if is_refcounted_type(&right.ty) {
                emit_release(builder, module, runtime, r);
            }
            Ok(result)
        }
        IrExprKind::WrappingBinOp { op, left, right } => {
            let l = lower_expr(builder, left, current_return_ty, env, func_ids_by_def, module, runtime)?;
            let r = lower_expr(builder, right, current_return_ty, env, func_ids_by_def, module, runtime)?;
            lower_binop_wrapping(builder, *op, l, r, expr.span)
        }
        IrExprKind::UnOp { op: UnaryOp::Neg, operand } | IrExprKind::WrappingUnOp { op: UnaryOp::Neg, operand }
            if *crate::text_scalar::scalar_of(&operand.ty) == Type::Duration => {
            let func = *runtime.time_operations.get(&crate::time_methods::TimeOperation::DurationNegate).ok_or_else(|| {
                CodegenError::cranelift("Duration negation was not declared", expr.span)
            })?;
            scalar_call::lower_scalar_negate(
                builder, func, operand, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        IrExprKind::UnOp { op, operand } | IrExprKind::WrappingUnOp { op, operand } if operand.ty == Type::Decimal => {
            decimal::lower_decimal_unop(
                builder, *op, operand, expr.span, current_return_ty, env, func_ids_by_def, module, runtime,
            )
        }
        IrExprKind::UnOp { op, operand } => {
            let v = lower_expr(builder, operand, current_return_ty, env, func_ids_by_def, module, runtime)?;
            if runtime.outage_plan.holds() && expr.ty == Type::Int {
                runtime.arith_held.set(runtime.outage_checked.replace(false));
            }
            let result = lower_unop(builder, *op, v, expr.span, module, runtime);
            runtime.arith_held.set(false);
            result
        }
        IrExprKind::WrappingUnOp { op, operand } => {
            let v = lower_expr(builder, operand, current_return_ty, env, func_ids_by_def, module, runtime)?;
            lower_unop_wrapping(builder, *op, v, expr.span)
        }
        IrExprKind::UnwrapGrounded { value } => {
            let grounded = lower_expr(
                builder,
                value,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            )?;
            // A grounded number is a heap value holding the number
            // (GM-4a): the number is read out and the value, which this
            // expression owns, is released. Every other grounded value is
            // the value itself.
            if crate::grounded_scalar(&value.ty) {
                return Ok(take_grounded_number(builder, module, runtime, grounded, &expr.ty));
            }
            // A grounded `Option` is a heap value holding the option
            // (GO-1): the option is read out and the holder released.
            if crate::grounded_option(&value.ty) {
                return Ok(take_grounded_option(builder, module, runtime, grounded, &expr.ty));
            }
            Ok(grounded)
        }
        IrExprKind::Call { kind, callee_name, args } => match kind {
            // Native local models NL-2b: a model with one output, imported
            // by the program's own file, called from an executable. The
            // runtime runs it through the interpreter's path and returns
            // its output tensor.
            // NL-2c: a model with several outputs answers with its
            // `Outputs` record, built by the runtime from the record's
            // decode plan.
            IrCallKind::Model { name, declared_in }
                if matches!(expr.ty, Type::Tensor { .. })
                    || matches!(expr.ty, Type::Struct(id) if crate::model_outputs_record::is_model_outputs_record(id)) =>
            {
                // In a library a hoisted call's failure is held (NL-5).
                let holds = runtime.outage_plan.holds() && runtime.outage_checked.replace(false);
                let outer_temporaries = runtime.return_temporaries.borrow().len();
                let mut inputs = Vec::with_capacity(args.len());
                for arg in args {
                    let (value, borrowed) = lower_container_maybe_borrowed(
                        builder, arg, current_return_ty, env, func_ids_by_def, module, runtime,
                    )?;
                    if !borrowed {
                        runtime.return_temporaries.borrow_mut().push(value);
                    }
                    inputs.push(value);
                }
                let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(
                    clir::StackSlotKind::ExplicitSlot,
                    (8 * inputs.len().max(1)) as u32,
                    3,
                ));
                for (index, value) in inputs.iter().enumerate() {
                    builder.ins().stack_store(*value, slot, (8 * index) as i32);
                }
                let inputs_ptr = builder.ins().stack_addr(I64, slot, 0);
                let count = builder.ins().iconst(I64, inputs.len() as i64);
                let alias = super::prompt::emit_string_const(builder, module, runtime, name, expr.span)?;
                let declared_in = model_module_key(builder, module, runtime, declared_in.as_deref(), name, expr.span)?;
                if holds {
                    set_runtime_may_hold(builder, module, runtime, true);
                }
                let output = if matches!(expr.ty, Type::Tensor { .. }) {
                    let call_ref = module.declare_func_in_func(runtime.model_call, builder.func);
                    let call = builder.ins().call(call_ref, &[alias, declared_in, inputs_ptr, count]);
                    builder.inst_results(call)[0]
                } else {
                    let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, &expr.ty, expr.span)?;
                    let plan = module.declare_data_in_func(plan, builder.func);
                    let plan = builder.ins().symbol_value(I64, plan);
                    let plan_len = builder.ins().iconst(I64, plan_len);
                    let table = module.declare_data_in_func(table, builder.func);
                    let table = builder.ins().symbol_value(I64, table);
                    let call_ref = module.declare_func_in_func(runtime.model_call_record, builder.func);
                    let call = builder.ins().call(call_ref, &[alias, declared_in, inputs_ptr, count, plan, plan_len, table]);
                    builder.inst_results(call)[0]
                };
                if holds {
                    set_runtime_may_hold(builder, module, runtime, false);
                }
                for value in runtime.return_temporaries.borrow_mut().drain(outer_temporaries..).rev() {
                    emit_release(builder, module, runtime, value);
                }
                Ok(output)
            }
            // NL-3a: `tok.encode(text)`, `tok.decode(ids)` and
            // `tok.count(text)` on a tokenizer the program's own file
            // imports, through the runtime's tokenizer path.
            IrCallKind::Tokenizer { name, operation, declared_in } => {
                let holds = runtime.outage_plan.holds() && runtime.outage_checked.replace(false);
                let (input, borrowed) = lower_container_maybe_borrowed(
                    builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                let alias = super::prompt::emit_string_const(builder, module, runtime, name, expr.span)?;
                let declared_in = model_module_key(builder, module, runtime, declared_in.as_deref(), name, expr.span)?;
                let index = match operation {
                    corvid_models::TokenizerOperation::Encode => 0,
                    corvid_models::TokenizerOperation::Decode => 1,
                    corvid_models::TokenizerOperation::Count => 2,
                };
                let call_ref = module.declare_func_in_func(runtime.tokenizer_calls[index], builder.func);
                if holds {
                    set_runtime_may_hold(builder, module, runtime, true);
                }
                let call = builder.ins().call(call_ref, &[alias, declared_in, input]);
                if holds {
                    set_runtime_may_hold(builder, module, runtime, false);
                }
                let output = builder.inst_results(call)[0];
                if !borrowed {
                    emit_release(builder, module, runtime, input);
                }
                Ok(output)
            }
            // NL-3b: `model.embed(text)` on a hosted model the program
            // declares or a local one its own file imports, through the
            // runtime's embedding path.
            // NL-3c: hosted `speak` and `draw` take the same shape, a model
            // name and one text, and answer `Bytes`.
            IrCallKind::Embed { model } | IrCallKind::Speak { model } | IrCallKind::Draw { model } => {
                let holds = runtime.outage_plan.holds() && runtime.outage_checked.replace(false);
                let (text, borrowed) = lower_container_maybe_borrowed(
                    builder, &args[0], current_return_ty, env, func_ids_by_def, module, runtime,
                )?;
                let name = super::prompt::emit_string_const(builder, module, runtime, model, expr.span)?;
                let callee = match kind {
                    IrCallKind::Speak { .. } => runtime.speak,
                    IrCallKind::Draw { .. } => runtime.draw,
                    _ => runtime.embed,
                };
                let call_ref = module.declare_func_in_func(callee, builder.func);
                if holds {
                    set_runtime_may_hold(builder, module, runtime, true);
                }
                let call = builder.ins().call(call_ref, &[name, text]);
                if holds {
                    set_runtime_may_hold(builder, module, runtime, false);
                }
                let vector = builder.inst_results(call)[0];
                if !borrowed {
                    emit_release(builder, module, runtime, text);
                }
                Ok(vector)
            }
            IrCallKind::Model { .. } | IrCallKind::Transcribe { .. } | IrCallKind::Rerank { .. } | IrCallKind::TranscribeHosted { .. } => {
                Err(CodegenError::not_supported(crate::map_support::NATIVE_TENSOR_REQUIREMENTS, expr.span))
            }
            IrCallKind::ClosureLocal { local_id, signature } if crate::native_function_type(signature, NativeTypeQuestion::Lowering) => {
                // In a library the call is hoisted and tested (LF-4b); its
                // mark is this call's, not a later operation's.
                runtime.outage_checked.set(false);
                let var = env.get(local_id).ok_or_else(|| CodegenError::cranelift("unbound callback", expr.span))?.0;
                let handle = builder.use_var(var);
                let mut operands = vec![handle];
                for arg in args {
                    operands.push(lower_expr(builder, arg, current_return_ty, env, func_ids_by_def, module, runtime)?);
                }
                // Each counted argument is given to the code behind the
                // value, which releases it; none is released here.
                let sig = builder.import_signature(callback::signature(module, signature, expr.span)?);
                let address = builder.ins().load(I64, MemFlags::trusted(), handle, 0);
                let call = builder.ins().call_indirect(sig, address, &operands);
                Ok(match builder.inst_results(call).first() {
                    Some(result) => *result,
                    None => builder.ins().iconst(I64, 0),
                })
            }
            // A function that is not a name (`handlers[0](x)`, `pick()(x)`,
            // `page.render(x)`): the callee is the first argument. It is
            // lowered to a reference this call owns, lent for the call
            // and released after it; the arguments are given, as above.
            IrCallKind::ClosureValue { signature } if crate::native_function_type(signature, NativeTypeQuestion::Lowering) => {
                runtime.outage_checked.set(false);
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(lower_expr(builder, arg, current_return_ty, env, func_ids_by_def, module, runtime)?);
                }
                let handle = operands[0];
                let sig = builder.import_signature(callback::signature(module, signature, expr.span)?);
                let address = builder.ins().load(I64, MemFlags::trusted(), handle, 0);
                let call = builder.ins().call_indirect(sig, address, &operands);
                let result = match builder.inst_results(call).first() {
                    Some(result) => *result,
                    None => builder.ins().iconst(I64, 0),
                };
                emit_release(builder, module, runtime, handle);
                Ok(result)
            }
            IrCallKind::ClosureLocal { .. } | IrCallKind::ClosureValue { .. } => {
                return Err(CodegenError::not_supported(
                    "closure calls run on the interpreter only",
                    expr.span,
                ));
            }
            IrCallKind::Agent { def_id } => {
                let checked = runtime.outage_checked.replace(false);
                let callee_id = func_ids_by_def.get(def_id).ok_or_else(|| {
                    CodegenError::cranelift(
                        format!("agent `{callee_name}` has no declared function id"),
                        expr.span,
                    )
                })?;
                let callee_ref = module.declare_func_in_func(*callee_id, builder.func);
                // Caller-side borrow peephole. For
                // each refcounted arg whose callee slot is Borrowed
                // (per the callee's `borrow_sig` populated by the
                // ownership pass) AND whose argument expression is a
                // bare `IrExprKind::Local`, we lower the Local
                // directly from its Variable without a retain, and
                // skip the paired post-call release. The callee
                // already skips its entry-retain + scope-exit release
                // for Borrowed params (17b-1b.1), so the whole
                // retain/release pair collapses on both sides.
                //
                // For Owned callee slots OR non-bare-Local args, the
                // original +0 ABI applies: lower_expr produces a +1
                // Owned, callee retains on entry (17b-1b.1 keeps this
                // for Owned), caller releases its +1 after the call.
                let callee_sig = runtime.agent_borrow_sigs.get(def_id);
                let mut arg_vals = Vec::with_capacity(args.len());
                // `needs_post_release[i]` = true iff the caller
                // produced a +1 that must be released post-call
                // (false when borrow peephole applies).
                let mut needs_post_release: Vec<bool> = Vec::with_capacity(args.len());
                for (i, a) in args.iter().enumerate() {
                    let is_ref = is_refcounted_type(&a.ty);
                    let callee_borrowed = callee_sig
                        .and_then(|s| s.get(i).copied())
                        .map(|b| matches!(b, corvid_ir::ParamBorrow::Borrowed))
                        .unwrap_or(false);
                    let arg_is_bare_local =
                        matches!(&a.kind, IrExprKind::Local { .. });
                    // Not inside a `match` arm: every argument hands the
                    // callee a reference, which the ownership pass
                    // reserves for a read outside an arm, so a callee
                    // that returns its parameter returns that reference.
                    // An arm's reads have no reservation and take their
                    // own, which the ordinary path below does.
                    if is_ref && callee_borrowed && arg_is_bare_local && !runtime.in_match_operand.get() {
                        // Borrow path: read the Variable directly, no retain.
                        if let IrExprKind::Local { local_id, name } = &a.kind {
                            let (var, _ty) = env.get(local_id).ok_or_else(|| {
                                CodegenError::cranelift(
                                    format!("no variable for local `{name}` — compiler bug"),
                                    a.span,
                                )
                            })?;
                            let v = builder.use_var(*var);
                            arg_vals.push(v);
                            needs_post_release.push(false);
                            continue;
                        }
                    }
                    // Normal path: +1 Owned, caller releases after call.
                    let v = lower_expr(
                        builder,
                        a,
                        current_return_ty,
                        env,
                        func_ids_by_def,
                        module,
                        runtime,
                    )?;
                    arg_vals.push(v);
                    needs_post_release.push(is_ref);
                }
                // A streaming agent's call opens its stream, and its body runs
                // as the stream is read (NS-6b). Its parameters are all owned,
                // so each argument is an owned value the stream keeps.
                if let Some(&entry) = runtime.streaming_entries.get(def_id) {
                    let Type::Stream(item_ty) = &expr.ty else {
                        return Err(CodegenError::cranelift(format!("streaming agent `{callee_name}` is not typed a stream"), expr.span));
                    };
                    return Ok(super::streaming::lower_streaming_call(builder, module, runtime, entry, &arg_vals, item_ty));
                }
                let budget = runtime.agent_budgets.get(def_id).copied();
                if let Some(bound) = budget {
                    emit_budget_scope_begin(builder, module, runtime, bound, expr.span)?;
                }
                // A call to a calc nests one deeper in a rule that runs it,
                // as the interpreter counts its calls (`rule_rounds`).
                let nests = runtime.rules.counting.get() != crate::rule_rounds::Counting::Not
                    && crate::rule_rounds::is_counted_call(callee_name);
                if nests {
                    super::rule_rounds::emit_call_enter(builder, module, runtime);
                }
                let call = builder.ins().call(callee_ref, &arg_vals);
                if nests {
                    super::rule_rounds::emit_call_leave(builder, module, runtime);
                }
                if budget.is_some() {
                    emit_budget_scope_end(builder, module, runtime);
                }
                let results = builder.inst_results(call);
                if matches!(expr.ty, Type::Nothing) {
                    if !results.is_empty() {
                        return Err(CodegenError::cranelift(
                            format!(
                                "agent `{callee_name}` returned {} values; native lowering expects 0 for `Nothing`",
                                results.len()
                            ),
                            expr.span,
                        ));
                    }
                } else if results.len() != 1 {
                    return Err(CodegenError::cranelift(
                        format!(
                            "agent `{callee_name}` returned {} values; native lowering expects exactly 1",
                            results.len()
                        ),
                        expr.span,
                    ));
                }
                let result = if matches!(expr.ty, Type::Nothing) {
                    builder.ins().iconst(I64, 0)
                } else {
                    results[0]
                };
                if runtime.outage_plan.fallible.contains(def_id) {
                    emit_outage_stop_unless_checked(builder, module, runtime, checked);
                }
                Ok(result)
            }
            IrCallKind::Tool { def_id, .. } => {
                let checked = runtime.outage_checked.replace(false);
                let tool = runtime.ir_tools.get(def_id).cloned().ok_or_else(|| {
                    CodegenError::cranelift(
                        format!(
                            "tool `{callee_name}` metadata missing from ir_tools — declare-pass invariant violated"
                        ),
                        expr.span,
                    )
                })?;

                // Arity cross-check — belt-and-braces vs. the
                // typechecker's check that already ran.
                if tool.params.len() != args.len() {
                    return Err(CodegenError::cranelift(
                        format!(
                            "tool `{callee_name}` declared with {} param(s) but called with {}",
                            tool.params.len(),
                            args.len()
                        ),
                        expr.span,
                    ));
                }
                // Every tool call is a runtime-owned call (native dispatch,
                // native scalar boundaries B2b): a connector operation, one
                // of the runtime's own tools, or a tool of the program's own,
                // which the runtime reaches through the tools library's
                // registered entry points. The runtime records it, replays
                // it, redacts and reveals its secrets, and decodes its answer
                // through the embedded plan, as on the interpreter.
                //
                // A grounded answer is the tool's plain answer with the
                // tool named as its source.
                // A tool of the program's own is reached by name, so the
                // binary keeps a reference to its `#[tool]` entry point:
                // the linker then pulls in the tools library's object,
                // whose startup registration the runtime dispatches to, and
                // a tool nobody implemented is still a link error. Library
                // targets get their tools from the host at run time.
                if !runtime.runtime_call_ops.contains(def_id) && !runtime.tools_at_run_time {
                    anchor_tool_entry(module, runtime, *def_id, &tool.name, expr.span)?;
                }
                let grounded = matches!(tool.return_ty, Type::Grounded(_));
                let mut plain = tool.clone();
                if let Type::Grounded(inner) = &tool.return_ty {
                    plain.return_ty = (**inner).clone();
                }
                let value = super::runtime_call::lower_runtime_call(
                    builder, &plain, args, expr, current_return_ty, env,
                    func_ids_by_def, module, runtime, runtime.outage_plan.holds() && checked,
                )?;
                emit_outage_stop_unless_checked(builder, module, runtime, checked);
                if grounded {
                    if !checked {
                        return emit_grounded_value_attestation(
                            builder, module, runtime, value, &tool.return_ty, &tool.name, 1.0, expr.span,
                        );
                    }
                    // A held outage left zero bits, which name no value to
                    // attest: the unwinding path passes them through.
                    let pending = module.declare_func_in_func(runtime.outage_pending, builder.func);
                    let pending = builder.ins().call(pending, &[]);
                    let pending = builder.inst_results(pending)[0];
                    let attest = builder.create_block();
                    let done = builder.create_block();
                    let result = builder.append_block_param(done, cl_type_for(&tool.return_ty, expr.span)?);
                    // No grounded number is made for a call that failed.
                    let unattested = if crate::grounded_scalar(&tool.return_ty) { builder.ins().iconst(I64, 0) } else { value };
                    builder.ins().brif(pending, done, &[unattested.into()], attest, &[]);
                    builder.switch_to_block(attest);
                    builder.seal_block(attest);
                    let attested = emit_grounded_value_attestation(
                        builder, module, runtime, value, &tool.return_ty, &tool.name, 1.0, expr.span,
                    )?;
                    builder.ins().jump(done, &[attested.into()]);
                    builder.switch_to_block(done);
                    builder.seal_block(done);
                    return Ok(result);
                }
                Ok(value)
            }
            // A prompt's arguments and reply cross in the public JSON form
            // through the embedded plan (B1b), text-held scalars included;
            // `lower_prompt_call` refuses a type with no native JSON form.
            IrCallKind::Prompt { def_id, route_arm, adversarial_of } => {
                lower_prompt_call(
                    builder,
                    module,
                    runtime,
                    *def_id,
                    *route_arm,
                    adversarial_of.as_deref(),
                    callee_name,
                    args,
                    current_return_ty,
                    env,
                    func_ids_by_def,
                    &expr.ty,
                    expr.span,
                )
            }
            IrCallKind::StructConstructor { def_id } | IrCallKind::EnumConstructor { def_id, .. } => {
                let def_id = &crate::conflict_record::sum_type_of(*def_id, &expr.ty);
                let ty = runtime.ir_types.get(def_id).ok_or_else(||
                    CodegenError::cranelift(format!("missing layout for `{callee_name}`"), expr.span))?;
                // A refinement message names the record, or the variant as the
                // interpreter does.
                let (fields, info, tag, owner) = if let IrCallKind::EnumConstructor { variant_index, .. } = kind {
                    let variant = ty.variants.get(*variant_index as usize).ok_or_else(||
                        CodegenError::cranelift("unknown constructor tag", expr.span))?;
                    (&variant.fields, runtime.variant_typeinfos.get(&(*def_id, *variant_index)), Some(*variant_index), variant.name.as_str())
                } else {
                    (&ty.fields, runtime.struct_typeinfos.get(def_id), None, ty.name.as_str())
                };
                let info = info.ok_or_else(|| CodegenError::cranelift("missing constructor typeinfo", expr.span))?;
                lower_struct_constructor(
                    builder, module, runtime, owner, fields, *info, tag,
                    args,
                    current_return_ty,
                    env,
                    func_ids_by_def,
                    expr.span,
                )
            }
            IrCallKind::Fixture { .. } => Err(CodegenError::cranelift(
                format!("test fixture `{callee_name}` is interpreter-only and cannot be lowered natively"),
                expr.span,
            )),
            IrCallKind::Unknown => Err(CodegenError::cranelift(
                format!("call to `{callee_name}` did not resolve — typecheck should have caught this"),
                expr.span,
            )),
        },
        IrExprKind::FieldAccess { target, field } => {
            let (offset, field_meta) = record_field(runtime, &target.ty, field, expr.span)?;
            let field_cl_ty = cl_type_for(&field_meta.ty, field_meta.span)?;

            // Borrow-at-use-site peephole: if the target is a bare
            // `IrExprKind::Local`, read the Variable directly with
            // no ownership-conversion retain, and skip the symmetric
            // post-extract release of the struct pointer. The load
            // of the field only reads the struct's memory; we never
            // mutate the struct's refcount. The Local's binding
            // stays Live — its scope-exit release handles cleanup.
            let (struct_ptr, struct_borrowed) = lower_container_maybe_borrowed(
                builder, target, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let field_val = builder.ins().load(
                field_cl_ty,
                cranelift_codegen::ir::MemFlags::trusted(),
                struct_ptr,
                offset,
            );
            // Retain refcounted field so caller gets an Owned ref.
            // This retain is NOT redundant pass traffic — it's the
            // ownership conversion from "field slot inside a parent"
            // to "standalone result value the caller owns." The .6d
            // pass cannot replace this because the extracted value
            // never gets an IR Local; it's an intermediate temp
            // known only to codegen. Pairs with the struct_ptr
            // release below when struct_ptr was a fresh temp.
            if is_refcounted_type(&field_meta.ty) {
                emit_retain(builder, module, runtime, field_val);
            }
            // A field of a grounded record carries the record's sources
            // (GR-1): they are gathered from the record before its pointer
            // is released and attached to the field. A number or boolean
            // field becomes a grounded number (GM-4a).
            // A field that is a grounded number has sources of its own:
            // the new number carries them, then the record's, at the
            // lower confidence, as the interpreter merges them.
            let field_val = if matches!(target.ty, Type::Grounded(_)) && crate::grounded_scalar(&field_meta.ty) {
                grounded_number::merge_field_sources(builder, module, runtime, struct_ptr, field_val, ungrounded(&field_meta.ty))?
            } else if matches!(target.ty, Type::Grounded(_)) {
                give_sources(builder, module, runtime, struct_ptr, field_val, &field_meta.ty)?
            } else {
                field_val
            };
            // Release the temp +1 on the struct pointer only if we
            // created one. `struct_borrowed = false` means the target
            // was a fresh temp (call result, constructor, nested field
            // access) not a bare Local — the .6d pass doesn't see
            // those, so codegen must drop unconditionally. Borrowed
            // reads have no +1 to release.
            if !struct_borrowed {
                emit_release(builder, module, runtime, struct_ptr);
            }
            Ok(field_val)
        }
        IrExprKind::Index { target, index } => {
            // An item read out of a grounded list is given the list's
            // sources, as a field of a grounded record is given the
            // record's. An item that is grounded already keeps its own.
            let item_of_grounded = match &target.ty {
                Type::Grounded(inner) => match inner.as_ref() {
                    Type::List(item) => Some(item.as_ref()),
                    _ => {
                        return Err(CodegenError::not_supported(
                            "an index into a grounded map is not yet supported by native code",
                            expr.span,
                        ))
                    }
                },
                _ => None,
            };
            // A grounded number as the index chooses what is read, so the
            // item takes its sources too, after the list's: an item a
            // grounded index chose is grounded though its list is not.
            let grounded_index = crate::grounded_scalar(&index.ty);
            let item_of_plain = match &target.ty {
                Type::List(item) if grounded_index => Some(item.as_ref()),
                _ => None,
            };
            let grounds_item = item_of_grounded.or(item_of_plain).filter(|item| !matches!(item, Type::Grounded(_)));
            // Element type from the Index expression's annotated type
            // (the type checker attaches the element type); the slot
            // holds the plain item.
            let elem_ty = grounds_item.cloned().unwrap_or_else(|| expr.ty.clone());
            let elem_cl_ty = cl_type_for(&elem_ty, expr.span)?;
            let elem_refcounted = is_refcounted_type(&elem_ty);

            // Same borrow-at-use-site trick
            // as FieldAccess — if the list target is a bare Local,
            // borrow it (no retain) and skip the post-extract release.
            // The bounds-check + load only read the list's memory;
            // never mutate its refcount or escape the pointer.
            let (list_ptr, list_borrowed) = lower_container_maybe_borrowed(
                builder, target, current_return_ty, env, func_ids_by_def, module, runtime,
            )?;
            let idx_val = lower_expr(
                builder,
                index,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            )?;
            // A grounded index is a heap value holding the number: the
            // number is read here, and the value is kept until its sources
            // are given to the item.
            let grounded_idx = grounded_index.then_some(idx_val);
            let idx_val = match grounded_idx {
                Some(cell) => read_grounded_number(builder, cell, &Type::Int),
                None => idx_val,
            };

            // A read the expansion hoisted in a library holds a bad index
            // instead of trapping (library failures LF-3b).
            if runtime.outage_plan.holds() && matches!(target.ty, Type::List(_)) {
                runtime.arith_held.set(runtime.outage_checked.replace(false));
            }
            let elem_addr = checked_list_slot(builder, module, runtime, list_ptr, idx_val, expr.span);
            runtime.arith_held.set(false);
            let elem_val = builder.ins().load(
                elem_cl_ty,
                cranelift_codegen::ir::MemFlags::trusted(),
                elem_addr,
                0,
            );
            // Retain extracted element as ownership conversion from
            // list slot → standalone caller-owned value. The .6d
            // pass can't replace this because the extracted value
            // never gets an IR Local. Pairs with list_ptr release.
            if elem_refcounted {
                emit_retain(builder, module, runtime, elem_val);
            }
            let elem_val = if grounds_item.is_some() {
                // The list's sources, then the index's, in the order the
                // interpreter records them.
                let begin = module.declare_func_in_func(runtime.grounded_sources_begin, builder.func);
                builder.ins().call(begin, &[]);
                let add = module.declare_func_in_func(runtime.grounded_sources_add, builder.func);
                if item_of_grounded.is_some() {
                    builder.ins().call(add, &[list_ptr]);
                }
                if let Some(cell) = grounded_idx {
                    builder.ins().call(add, &[cell]);
                }
                attach_gathered_sources(builder, module, runtime, elem_val, &elem_ty)?
            } else {
                elem_val
            };
            if let Some(cell) = grounded_idx {
                emit_release(builder, module, runtime, cell);
            }
            // Release the temp +1 on the list pointer only if we
            // actually took one. `list_borrowed = false` means the
            // target was a fresh temp, not a bare Local — the .6d
            // pass doesn't see internal temps, so codegen drops
            // unconditionally. Borrowed reads have no +1 to drop.
            if !list_borrowed {
                emit_release(builder, module, runtime, list_ptr);
            }
            Ok(elem_val)
        }
        IrExprKind::List { items } => {
            let Type::List(elem_ty) = &expr.ty else {
                return Err(CodegenError::not_supported("list literal with this element type", expr.span));
            };
            let count = builder.ins().iconst(I64, items.len() as i64);
            let list_ptr = allocate_slots(builder, module, runtime, elem_ty, count, expr.span)?;
            let slots = builder.ins().load(I64, MemFlags::trusted(), list_ptr, 8);
            for (i, item) in items.iter().enumerate() {
                let item_val = lower_expr(
                    builder,
                    item,
                    current_return_ty,
                    env,
                    func_ids_by_def,
                    module,
                    runtime,
                )?;
                let offset = (i as i32) * 8;
                builder.ins().store(
                    cranelift_codegen::ir::MemFlags::trusted(),
                    item_val,
                    slots,
                    offset,
                );
                let initialized = builder.ins().iconst(I64, (i + 1) as i64);
                builder.ins().store(MemFlags::trusted(), initialized, list_ptr, 0);
            }
            Ok(list_ptr)
        }
        IrExprKind::WeakNew { strong } => {
            let strong_val = lower_expr(
                builder,
                strong,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            )?;
            let weak_new_ref = module.declare_func_in_func(runtime.weak_new, builder.func);
            let call = builder.ins().call(weak_new_ref, &[strong_val]);
            let weak_ptr = builder.inst_results(call)[0];
            Ok(weak_ptr)
        }
        IrExprKind::WeakUpgrade { weak } => {
            let weak_val = lower_expr(
                builder,
                weak,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            )?;
            let weak_upgrade_ref =
                module.declare_func_in_func(runtime.weak_upgrade, builder.func);
            let call = builder.ins().call(weak_upgrade_ref, &[weak_val]);
            let upgraded = builder.inst_results(call)[0];
            Ok(upgraded)
        }
        IrExprKind::ResultOk { inner } if is_native_result_type(&expr.ty) => lower_result_constructor(
            builder,
            expr,
            inner,
            RESULT_TAG_OK,
            current_return_ty,
            env,
            func_ids_by_def,
            module,
            runtime,
        ),
        IrExprKind::ResultErr { inner } if is_native_result_type(&expr.ty) => lower_result_constructor(
            builder,
            expr,
            inner,
            RESULT_TAG_ERR,
            current_return_ty,
            env,
            func_ids_by_def,
            module,
            runtime,
        ),
        // Result/Option construction and `?` / `try-retry` control
        // flow are native only for the current principled subset:
        //   * nullable-pointer `Option<T>` when `T` is refcounted
        //   * wide scalar `Option<Int|Bool|Float>`
        //   * one-word `Result<T, E>`
        //   * `try ... retry` over the native `Result<T, E>` subset
        //
        // Any shape outside that subset still gets a clean,
        // actionable boundary here. The `cl_type_for` path above
        // will typically fire first for bindings, but these arms are
        // the load-bearing fallback for intermediate expressions and
        // other positions the typecheck doesn't intercept.
        IrExprKind::ResultOk { .. } | IrExprKind::ResultErr { .. } => {
            Err(CodegenError::not_supported(
                "`Result<T, E>` construction (`Ok(...)` / `Err(...)`) — native tagged-union lowering is not implemented yet; use the interpreter tier (`corvid run --target interpreter`) until then",
                expr.span,
            ))
        }
        IrExprKind::OptionSome { inner } => {
            if option_uses_wrapper(&expr.ty) {
                let payload_ty = match &expr.ty {
                    Type::Option(inner_ty) => &**inner_ty,
                    _ => unreachable!("option wrapper gate requires Option<T> type"),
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
                emit_option_wrapper_value(builder, module, runtime, &expr.ty, payload, payload_ty, expr.span)
            } else if is_refcounted_type(&expr.ty) {
                lower_expr(
                    builder,
                    inner,
                    current_return_ty,
                    env,
                    func_ids_by_def,
                    module,
                    runtime,
                )
            } else {
                Err(CodegenError::not_supported(
                    "`Some(...)` — native codegen currently supports nullable-pointer `Option<T>` when `T` is refcounted plus wide scalar `Option<Int|Bool|Float>`",
                    expr.span,
                ))
            }
        }
        IrExprKind::OptionNone => {
            Ok(builder.ins().iconst(I64, 0))
        }
        IrExprKind::TryPropagate { inner } => match &inner.ty {
            Type::Result(_, _) => lower_try_propagate_result(
                builder,
                expr,
                inner,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            ),
            _ => lower_try_propagate_option(
                builder,
                expr,
                inner,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            ),
        },
        IrExprKind::Outage(outage) => lower_outage(
            builder, expr, outage, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::TrustBoundary { inner } => lower_expr(
            builder,
            inner,
            current_return_ty,
            env,
            func_ids_by_def,
            module,
            runtime,
        ),
        IrExprKind::TryRetry {
            body,
            attempts,
            backoff,
            timeout_ms,
            fallback,
            failure: _,
        } => {
            if fallback.is_some() {
                // The expansion pass turned every `try ... else` native code
                // catches exactly into a loop; this one it could not. The
                // tier picker routes these to the interpreter first.
                let reason = runtime
                    .outage_plan
                    .try_refusal(body)
                    .unwrap_or_else(|| "it cannot be lowered natively".to_string());
                return Err(CodegenError::not_supported(
                    format!("this `try ... else` runs on the interpreter: {reason}"),
                    expr.span,
                ));
            }
            if timeout_ms.is_some() {
                // The expansion turned every timed `try` it can catch into
                // its loop; this one it could not.
                let reason = runtime
                    .outage_plan
                    .try_refusal(body)
                    .unwrap_or_else(|| "it cannot be lowered natively".to_string());
                return Err(CodegenError::not_supported(format!("this `try ... timeout` runs on the interpreter: {reason}"), expr.span));
            }
            match &body.ty {
            Type::Result(_, _) => lower_try_retry_result(
                builder,
                expr,
                body,
                *attempts,
                *backoff,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            ),
            Type::Option(_) => lower_try_retry_option(
                builder,
                expr,
                body,
                *attempts,
                *backoff,
                current_return_ty,
                env,
                func_ids_by_def,
                module,
                runtime,
            ),
            _ => Err(CodegenError::not_supported(
                "`try ... on error retry ...` in native code currently supports only native `Result<T, E>` and `Option<T>` bodies",
                expr.span,
            )),
        }
        }
        IrExprKind::Replay { .. } => Err(CodegenError::not_supported(
            "`replay` expressions require runtime pattern-dispatch over a recorded trace; they are not compiled to native code yet. Use the interpreter (`corvid run --target interpreter`).",
            expr.span,
        )),
        IrExprKind::StreamSplitBy { stream, key } => stream_fan_out::lower_split_by(
            builder, expr, stream, key, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::StreamMerge { groups, policy } => stream_fan_out::lower_merge(
            builder, expr, groups, *policy, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::StreamOrderedBy { stream, policy } => stream_fan_out::lower_ordered_by(
            builder, expr, stream, *policy, current_return_ty, env, func_ids_by_def, module, runtime,
        ),
        IrExprKind::StreamResumeToken { .. }
        | IrExprKind::ResumeStream { .. }
        | IrExprKind::Ask { .. }
        | IrExprKind::Choose { .. } => {
            Err(CodegenError::not_supported(
                "human-boundary and stream combinators are interpreter-backed in this release; use the interpreter tier (`corvid run --target interpreter`)",
                expr.span,
            ))
        }
    }
}

/// Keep the binary linked against `tool_name`'s `#[tool]` JSON entry
/// point (`__corvid_tool_json_<name>`), once per tool: an exported data
/// object holding its address. See the tool call above.
fn anchor_tool_entry(
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    def_id: DefId,
    tool_name: &str,
    span: Span,
) -> Result<(), CodegenError> {
    if runtime.tool_wrapper_ids.borrow().contains_key(&def_id) {
        return Ok(());
    }
    let mangled: String = tool_name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(format!("link tool `{tool_name}`: {e}"), span);
    let mut signature = module.make_signature();
    signature.params.extend([AbiParam::new(I64), AbiParam::new(I64), AbiParam::new(I64)]);
    signature.returns.push(AbiParam::new(I64));
    let entry = module
        .declare_function(&format!("__corvid_tool_json_{mangled}"), Linkage::Import, &signature)
        .map_err(error)?;
    let anchor = module
        .declare_data(&format!("__corvid_linked_tool_{mangled}"), Linkage::Export, false, false)
        .map_err(error)?;
    let mut data = DataDescription::new();
    data.set_align(8);
    data.define(vec![0u8; 8].into_boxed_slice());
    let entry_ref = module.declare_func_in_data(entry, &mut data);
    data.write_function_addr(0, entry_ref);
    module.define_data(anchor, &data).map_err(error)?;
    runtime.tool_wrapper_ids.borrow_mut().insert(def_id, entry);
    Ok(())
}

/// Native outage unwinding (recoverable failures TE-3). See
/// `docs/proposals/native-recoverable-failures.md`.
#[allow(clippy::too_many_arguments)]
fn lower_outage(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    outage: &corvid_ir::IrOutage,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    match outage {
        corvid_ir::IrOutage::Checked(inner) => {
            // The statement after this one tests the slot.
            runtime.outage_checked.set(true);
            // A hoisted operation that is not a call (Decimal or time
            // arithmetic in a library) runs with the runtime allowed to
            // hold its failure, since the test follows (LF-3c).
            let holds = runtime.outage_plan.holds() && !matches!(inner.kind, IrExprKind::Call { .. });
            if holds {
                set_runtime_may_hold(builder, module, runtime, true);
            }
            let value = lower_expr(builder, inner, current_return_ty, env, func_ids_by_def, module, runtime);
            if holds {
                set_runtime_may_hold(builder, module, runtime, false);
            }
            // The mark is for the inner expression's own operation; one it
            // did not take (a Decimal method, a list transform) must not
            // reach the next operation lowered, such as the first one in a
            // lambda compiled inline, which has no test after it (LF-4b).
            runtime.outage_checked.set(false);
            value
        }
        corvid_ir::IrOutage::Pending => {
            // One load of the runtime's flag, not a call (LF-3).
            let flag = module.declare_data_in_func(runtime.outage_flag, builder.func);
            let address = builder.ins().symbol_value(I64, flag);
            let held = builder.ins().load(I8, clir::MemFlags::trusted(), address, 0);
            Ok(builder.ins().icmp_imm(IntCC::NotEqual, held, 0))
        }
        corvid_ir::IrOutage::Clear { by_fallback } => {
            let taken = if *by_fallback { runtime.outage_taken_by_fallback } else { runtime.outage_clear };
            let clear = module.declare_func_in_func(taken, builder.func);
            builder.ins().call(clear, &[]);
            Ok(builder.ins().iconst(I8, 1))
        }
        corvid_ir::IrOutage::Unwind => Ok(match cl_type_for(&expr.ty, expr.span)? {
            F64 => builder.ins().f64const(0.0),
            ty => builder.ins().iconst(ty, 0),
        }),
        corvid_ir::IrOutage::DeadlineBegin(milliseconds) => {
            let begin = module.declare_func_in_func(runtime.deadline_begin, builder.func);
            let milliseconds = builder.ins().iconst(I64, (*milliseconds).min(i64::MAX as u64) as i64);
            builder.ins().call(begin, &[milliseconds]);
            Ok(builder.ins().iconst(I64, 0))
        }
        corvid_ir::IrOutage::DeadlineDepth => {
            let depth = module.declare_func_in_func(runtime.deadline_depth, builder.func);
            let call = builder.ins().call(depth, &[]);
            Ok(builder.inst_results(call)[0])
        }
        corvid_ir::IrOutage::PendingFor(depth) => {
            let depth = lower_expr(builder, depth, current_return_ty, env, func_ids_by_def, module, runtime)?;
            let pending = module.declare_func_in_func(runtime.outage_pending_for, builder.func);
            let call = builder.ins().call(pending, &[depth]);
            let held = builder.inst_results(call)[0];
            Ok(builder.ins().icmp_imm(IntCC::NotEqual, held, 0))
        }
        corvid_ir::IrOutage::DeadlineEnd => {
            let end = module.declare_func_in_func(runtime.deadline_end, builder.func);
            builder.ins().call(end, &[]);
            Ok(builder.ins().iconst(I64, 0))
        }
        // The runtime builds the `Failure` record from the held outage
        // through the decode plan of the native record, as
        // `find_regex` builds a `RegexMatch`.
        corvid_ir::IrOutage::Failure => {
            let (plan, plan_len, table) = super::public_json::json_plan(module, runtime, &expr.ty, expr.span)?;
            let plan = module.declare_data_in_func(plan, builder.func);
            let plan = builder.ins().symbol_value(I64, plan);
            let plan_len = builder.ins().iconst(I64, plan_len);
            let table = module.declare_data_in_func(table, builder.func);
            let table = builder.ins().symbol_value(I64, table);
            let failure = module.declare_func_in_func(runtime.outage_failure, builder.func);
            let call = builder.ins().call(failure, &[plan, plan_len, table]);
            Ok(builder.inst_results(call)[0])
        }
    }
}

/// After a call that can raise an outage: unless the caller tests the
/// slot itself (`IrOutage::Checked`), stop the program on an outage, as
/// native code did at the failing call. `checked` is the flag read when
/// the call's lowering began.
pub(super) fn emit_outage_stop_unless_checked(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    checked: bool,
) {
    if !checked {
        let stop = module.declare_func_in_func(runtime.outage_stop_if_pending, builder.func);
        builder.ins().call(stop, &[]);
    }
}
