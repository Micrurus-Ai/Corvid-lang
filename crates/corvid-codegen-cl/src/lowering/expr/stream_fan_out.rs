//! Stream fan-out in native code: `split_by`, `merge` and `ordered_by`.
//! Each is one runtime call (`corvid-runtime/src/ffi_bridge/
//! stream_fan_out.rs`) that takes the stream or list of streams it is
//! given, as the ownership pass reads it (a consuming operand). This module
//! passes it what the program's types say: the key's offset and equality
//! layout, the item order, and the typeinfos of the lists it builds.
//!
//! A call answers null when a source failed, with the failure held; the
//! outage plan counts each as able to fail, so the expansion pass tests
//! after it.

use super::*;
use corvid_ir::StreamMergePolicy;
use corvid_runtime::merge_order::MergeOrder;

/// The order the runtime is told for `policy`.
fn merge_order(policy: StreamMergePolicy) -> MergeOrder {
    match policy {
        StreamMergePolicy::Fifo => MergeOrder::Fifo,
        StreamMergePolicy::FairRoundRobin => MergeOrder::FairRoundRobin,
        StreamMergePolicy::Sorted => MergeOrder::Sorted,
    }
}

/// The item type of the native stream `ty`.
fn item_of(ty: &Type, span: Span) -> Result<&Type, CodegenError> {
    crate::native_stream_item(ty).ok_or_else(|| CodegenError::cranelift(format!("stream fan-out over a stream native code does not hold: {ty:?}"), span))
}

/// The address of the typeinfo of a list of `element`.
fn list_info(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs, element: &Type, span: Span) -> Result<ClValue, CodegenError> {
    let info = runtime
        .list_typeinfos
        .get(element)
        .ok_or_else(|| CodegenError::cranelift(format!("missing list element typeinfo for {}", runtime.type_name(element)), span))?;
    let data = module.declare_data_in_func(*info, builder.func);
    Ok(builder.ins().symbol_value(I64, data))
}

/// What `list.sort()` sorts items of the type `item` by (their equality
/// layout), or 0 when the order does not sort. The checker refuses a
/// sorted stream of anything a list cannot sort.
fn sort_kind(order: MergeOrder, item: &Type, span: Span) -> Result<i64, CodegenError> {
    if order != MergeOrder::Sorted {
        return Ok(0);
    }
    crate::native_list_sort(&Type::List(Box::new(item.clone())))
        .map(|layout| layout as i64)
        .ok_or_else(|| CodegenError::cranelift(format!("a sorted stream of {item:?}, which a list cannot sort"), span))
}

/// `stream.split_by(key)`: a list of streams, one per group.
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_split_by(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    stream: &IrExpr,
    key: &str,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let item = item_of(&stream.ty, expr.span)?;
    let (offset, field) = record_field(runtime, item, key, expr.span)?;
    let layout = super::super::equality::equality_layout(module, runtime, &field.ty, expr.span)?;
    let source = lower_expr(builder, stream, current_return_ty, env, func_ids_by_def, module, runtime)?;
    let offset = builder.ins().iconst(I64, i64::from(offset));
    let layout = module.declare_data_in_func(layout, builder.func);
    let layout = builder.ins().symbol_value(I64, layout);
    let items_info = list_info(builder, module, runtime, item, expr.span)?;
    let groups_info = list_info(builder, module, runtime, &stream.ty, expr.span)?;
    let split = module.declare_func_in_func(runtime.stream_split_by, builder.func);
    let call = builder.ins().call(split, &[source, offset, layout, items_info, groups_info]);
    Ok(builder.inst_results(call)[0])
}

/// `merge(groups)` and `merge(groups).ordered_by(policy)`: one stream.
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_merge(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    groups: &IrExpr,
    policy: StreamMergePolicy,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let item = item_of(&expr.ty, expr.span)?;
    let order = merge_order(policy);
    let sort = sort_kind(order, item, expr.span)?;
    let sources = lower_expr(builder, groups, current_return_ty, env, func_ids_by_def, module, runtime)?;
    let order = builder.ins().iconst(I64, order.code());
    let sort = builder.ins().iconst(I64, sort);
    let items_info = list_info(builder, module, runtime, item, expr.span)?;
    let counted = builder.ins().iconst(I64, i64::from(is_refcounted_type(item)));
    let merge = module.declare_func_in_func(runtime.stream_merge, builder.func);
    let call = builder.ins().call(merge, &[sources, order, sort, items_info, counted]);
    Ok(builder.inst_results(call)[0])
}

/// `stream.ordered_by(policy)` on a stream that is not a merge: the stream
/// itself, as on the interpreter, unless it is to be sorted.
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_ordered_by(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    stream: &IrExpr,
    policy: StreamMergePolicy,
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let source = lower_expr(builder, stream, current_return_ty, env, func_ids_by_def, module, runtime)?;
    let order = merge_order(policy);
    if order != MergeOrder::Sorted {
        return Ok(source);
    }
    let item = item_of(&stream.ty, expr.span)?;
    let sort = builder.ins().iconst(I64, sort_kind(order, item, expr.span)?);
    let items_info = list_info(builder, module, runtime, item, expr.span)?;
    let counted = builder.ins().iconst(I64, i64::from(is_refcounted_type(item)));
    let sorted = module.declare_func_in_func(runtime.stream_sorted, builder.func);
    let call = builder.ins().call(sorted, &[source, sort, items_info, counted]);
    Ok(builder.inst_results(call)[0])
}
