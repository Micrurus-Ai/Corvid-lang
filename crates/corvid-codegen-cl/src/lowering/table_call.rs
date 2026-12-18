//! A table operation from native code: `Note.get(id)`, `Note.insert(row)`,
//! `Note.add(text)`, `Note.save(row)` and `Note.delete(row)`.
//!
//! Native code does not open the database itself. It encodes each argument
//! with the public JSON mapping (the key values for `get`, the row for
//! `insert`, `save` and `delete`, each value for `add`) and hands the call
//! to the runtime (`corvid_table_get`, `_insert`, `_add`, `_save`,
//! `_delete`), which runs it through the same table code the interpreter
//! uses and decodes the answer into the call's type with the plan embedded
//! here: the row, `Option<Row>` or `Result<Row, Conflict<Row>>`. The table is named by its number in the declaration the
//! program registered at start-up (`crate::native_tables`). See
//! `docs/proposals/tables-in-native-code.md`.

use super::*;
use super::expr::lower_container_maybe_borrowed;
use super::public_json::{json_plan, lower_json_encode};

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_table_op(
    builder: &mut FunctionBuilder,
    op: corvid_types::TableOp,
    table: &corvid_ir::IrTable,
    args: &[IrExpr],
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    scope_stack: &Vec<Vec<(LocalId, Variable)>>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let verb = op.verb();
    let entry = match op {
        corvid_types::TableOp::Get => runtime.table_get,
        corvid_types::TableOp::Insert => runtime.table_insert,
        corvid_types::TableOp::Add => runtime.table_add,
        corvid_types::TableOp::Save => runtime.table_save,
        corvid_types::TableOp::Delete => runtime.table_delete,
    };
    // Unless a test of the outage slot follows (`IrOutage::Checked`), a
    // database failure stops the program after the call, as a failing
    // call's does.
    let checked = runtime.outage_checked.replace(false);
    if !runtime.tables_run_here {
        return Err(CodegenError::not_supported(
            format!(
                "`{}.{}` {verb} a table, which this build cannot do, because it registers no tables before its runtime starts; it runs on the interpreter (`corvid run --target interp`, `corvid serve`) and in a built program, server, job runner or library",
                table.name,
                op.name(),
            ),
            expr.span,
        ));
    }
    let number = *runtime.tables.numbers.get(&table.def_id).ok_or_else(|| {
        CodegenError::cranelift(
            format!("table `{}` was not numbered for the runtime; internal compiler error", table.name),
            expr.span,
        )
    })?;

    // `add` takes the row's values without its numbered key and its
    // revision. The runtime takes them as given, so each is held here
    // against its field's rule, with the interpreter's sentence, as a
    // record built in native code holds it.
    let added_fields: Vec<&corvid_ir::IrField> = match op {
        corvid_types::TableOp::Add => {
            let record = runtime.ir_types.get(&table.def_id).ok_or_else(|| {
                CodegenError::cranelift(format!("table `{}` has no record type; internal compiler error", table.name), expr.span)
            })?;
            let fields: Vec<&corvid_ir::IrField> = record
                .fields
                .iter()
                .filter(|field| field.name != "revision" && !table.keys.contains(&field.name))
                .collect();
            if fields.len() != args.len() {
                return Err(CodegenError::cranelift(
                    format!("`{}.add` has {} values for {} fields; internal compiler error", table.name, args.len(), fields.len()),
                    expr.span,
                ));
            }
            fields
        }
        _ => Vec::new(),
    };

    // Each argument as public JSON text, in the call's order. A computed
    // value lives until the call returns.
    let outer_temporaries = runtime.return_temporaries.borrow().len();
    let mut encoded = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        let (value, borrowed) = lower_container_maybe_borrowed(
            builder, arg, current_return_ty, env, scope_stack, func_ids_by_def, module, runtime,
        )?;
        if !borrowed && is_refcounted_type(&arg.ty) {
            runtime.return_temporaries.borrow_mut().push(value);
        }
        if let Some(field) = added_fields.get(index) {
            super::expr::hold_refinement(builder, module, runtime, &table.name, field, value, false, arg.span)?;
        }
        encoded.push(lower_json_encode(builder, module, runtime, &arg.ty, value, arg.span)?);
    }
    let texts = builder.create_sized_stack_slot(clir::StackSlotData::new(
        clir::StackSlotKind::ExplicitSlot,
        (encoded.len().max(1) * 8) as u32,
        3,
    ));
    for (index, text) in encoded.iter().enumerate() {
        builder.ins().stack_store(*text, texts, (index * 8) as i32);
    }
    let args_ptr = builder.ins().stack_addr(I64, texts, 0);
    let arg_count = builder.ins().iconst(I64, encoded.len() as i64);
    let table_number = builder.ins().iconst(I64, number);

    // The answer, decoded by the runtime into the operation's type.
    let (plan, plan_len, typeinfos) = json_plan(module, runtime, &expr.ty, expr.span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let typeinfos = module.declare_data_in_func(typeinfos, builder.func);
    let typeinfos = builder.ins().symbol_value(I64, typeinfos);
    let payload_slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8, 3));
    let payload = builder.ins().stack_addr(I64, payload_slot, 0);

    let call_ref = module.declare_func_in_func(entry, builder.func);
    builder
        .ins()
        .call(call_ref, &[table_number, args_ptr, arg_count, plan, plan_len, typeinfos, payload]);

    for text in encoded {
        emit_release(builder, module, runtime, text);
    }
    for value in runtime.return_temporaries.borrow_mut().drain(outer_temporaries..).rev() {
        emit_release(builder, module, runtime, value);
    }
    // A database that fails is an outage, which the runtime holds, writing
    // `0`, while the program catches outages natively. The expansion pass
    // hoists the operation and tests the slot after it, so the outage
    // unwinds to a `try`; an operation it does not hoist stops the program
    // here, as an uncaught outage does on the interpreter.
    super::expr::emit_outage_stop_unless_checked(builder, module, runtime, checked);

    Ok(builder.ins().stack_load(I64, payload_slot, 0))
}
