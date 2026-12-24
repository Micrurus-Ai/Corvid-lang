//! A table operation from native code: `Note.get(id)`, `Note.insert(row)`,
//! `Note.add(text)`, `Note.save(row)` and `Note.delete(row)`, and a query
//! of its rows: `Note.where(n -> n.done == false).order_by(n -> n.due)
//! .take(10)`.
//!
//! Native code does not open the database itself. It encodes each argument
//! with the public JSON mapping (the key values for `get`, the row for
//! `insert`, `save` and `delete`, each value for `add`) and hands the call
//! to the runtime (`corvid_table_get`, `_insert`, `_add`, `_save`,
//! `_delete`), which runs it through the same table code the interpreter
//! uses and decodes the answer into the call's type with the plan embedded
//! here: the row, `Option<Row>`, `Result<Row, Conflict<Row>>` or
//! `List<Row>`. The table is named by its number in the declaration the
//! program registered at start-up (`crate::native_tables`). A query's
//! condition never runs here: it is the runtime's `DeclaredQuery`, written
//! as JSON beside the call, and only the values it compares are computed,
//! in the order `corvid_ir::table_query_operands` gives them. See
//! `docs/proposals/tables-in-native-code.md`.

use super::*;
use super::expr::lower_container_maybe_borrowed;
use super::public_json::{json_plan, lower_json_encode, lower_stored_encode};

#[allow(clippy::too_many_arguments)]
pub(super) fn lower_table_op(
    builder: &mut FunctionBuilder,
    op: corvid_types::TableOp,
    table: &corvid_ir::IrTable,
    args: &[IrExpr],
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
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
    let number = table_number(runtime, table, &format!("`{}.{}` {verb} a table", table.name, op.name()), expr.span)?;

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

    let args: Vec<&IrExpr> = args.iter().collect();
    call_table(builder, entry, number, None, &args, table, &added_fields, expr, checked, current_return_ty, env, func_ids_by_def, module, runtime)
}

/// `Book.where(...).order_by(...).take(n)`: the query's rows, or its
/// aggregate stage's value, through `corvid_table_query`. A `nearest`
/// stage's vector goes after the condition's values, and the runtime ranks
/// the rows (`Runtime::answer_nearest`); a grouped stage's map is read in
/// the database's order.
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_table_query(
    builder: &mut FunctionBuilder,
    table: &corvid_ir::IrTable,
    filter: &Option<corvid_ir::IrTableFilter>,
    order: Option<&str>,
    descending: bool,
    nearest: &Option<corvid_ir::IrNearest>,
    take: &Option<Box<IrExpr>>,
    aggregate: Option<&corvid_ir::IrQueryAggregate>,
    expr: &IrExpr,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let checked = runtime.outage_checked.replace(false);
    let number = table_number(runtime, table, &format!("a query of `{}` reads a table", table.name), expr.span)?;
    let records = |table: &corvid_ir::IrTable| runtime.ir_types.get(&table.def_id);
    let mut declared = corvid_runtime::tables::DeclaredQuery::from_ir(filter.as_ref(), order, descending, take.is_some(), aggregate, &records)
        .map_err(|why| CodegenError::cranelift(format!("{why}; internal compiler error"), expr.span))?;
    declared.nearest = nearest.as_ref().map(|nearest| nearest.column.clone());
    let declared = serde_json::to_string(&declared).expect("a declared query is written as JSON");
    let query = super::expr::lower_string_literal(builder, module, runtime, &declared, expr.span)?;
    let operands = corvid_ir::table_query_operands(filter, nearest, take);
    call_table(builder, runtime.table_query, number, Some(query), &operands, table, &[], expr, checked, current_return_ty, env, func_ids_by_def, module, runtime)
}

/// The table's number for the runtime, or the refusal for a build that
/// registers no tables. `what` says what the call does, for the refusal.
fn table_number(runtime: &RuntimeFuncs, table: &corvid_ir::IrTable, what: &str, span: Span) -> Result<i64, CodegenError> {
    if !runtime.tables_run_here {
        return Err(CodegenError::not_supported(
            format!(
                "{what}, which this build cannot do, because it registers no tables before its runtime starts; it runs on the interpreter (`corvid run --target interp`, `corvid serve`) and in a built program, server, job runner or library",
            ),
            span,
        ));
    }
    runtime.tables.numbers.get(&table.def_id).copied().ok_or_else(|| {
        CodegenError::cranelift(format!("table `{}` was not numbered for the runtime; internal compiler error", table.name), span)
    })
}

/// Call a table entry point: `entry(table, [leading], texts, count, plan,
/// plan_len, typeinfos, payload)`, each of `args` encoded as public JSON
/// text, and the answer decoded into `expr`'s type. `added_fields` holds
/// `add`'s fields, each value held against its rule before the call.
#[allow(clippy::too_many_arguments)]
fn call_table(
    builder: &mut FunctionBuilder,
    entry: FuncId,
    number: i64,
    leading: Option<ClValue>,
    args: &[&IrExpr],
    table: &corvid_ir::IrTable,
    added_fields: &[&corvid_ir::IrField],
    expr: &IrExpr,
    checked: bool,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    // Each argument as public JSON text, in the call's order. A computed
    // value lives until the call returns.
    let outer_temporaries = runtime.return_temporaries.borrow().len();
    let mut encoded = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        // A bare `None` (`b.due == None`) has no element type to encode
        // by, and its public JSON is `null` whatever the type.
        if matches!(arg.kind, IrExprKind::OptionNone) {
            encoded.push(super::expr::lower_string_literal(builder, module, runtime, "null", arg.span)?);
            continue;
        }
        let (value, borrowed) = lower_container_maybe_borrowed(
            builder, arg, current_return_ty, env, func_ids_by_def, module, runtime,
        )?;
        if !borrowed && is_refcounted_type(&arg.ty) {
            runtime.return_temporaries.borrow_mut().push(value);
        }
        if let Some(field) = added_fields.get(index) {
            super::expr::hold_refinement(builder, module, runtime, &table.name, field, value, false, arg.span)?;
        }
        // A value holding a `Secret` or an `Embedding` is a row with a
        // sealed or an embedding column, written with each secret's text
        // and each vector, for the runtime to store.
        let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
        let encoded_value = if !super::public_json::native_json_encodable_type(&arg.ty, &types) && super::public_json::native_table_row_form(&arg.ty, &types) {
            lower_stored_encode(builder, module, runtime, &arg.ty, value, arg.span)?
        } else {
            lower_json_encode(builder, module, runtime, &arg.ty, value, arg.span)?
        };
        encoded.push(encoded_value);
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
    let mut call_args = vec![table_number];
    call_args.extend(leading);
    call_args.extend([args_ptr, arg_count, plan, plan_len, typeinfos, payload]);
    builder.ins().call(call_ref, &call_args);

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
