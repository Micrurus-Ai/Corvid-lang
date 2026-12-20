//! `form_for`, `button_for`, `address_for` and the fields a page script
//! reads, in a built program (docs/proposals/forms-in-native-code.md).
//!
//! Nothing is drawn here. Each value is encoded as its public JSON by
//! the encoder `to_json` uses, and handed with its type's decode plan to
//! the runtime, which draws with the one drawing the interpreter calls
//! (`corvid_runtime::browser_forms`). Operands are evaluated in the order
//! the interpreter evaluates them: the receiver, then each argument.

use super::*;
use crate::lowering::public_json::json_plan;
use corvid_types::BuiltinMethodKind;

/// Whether native code draws the form builtin `kind`. Every form value
/// crosses as public JSON, so a value native code cannot encode is
/// refused where it is used, as `to_json` refuses one.
pub(super) fn is_native_form_builtin(kind: BuiltinMethodKind) -> bool {
    matches!(
        kind,
        BuiltinMethodKind::RouteForm
            | BuiltinMethodKind::ActionForm
            | BuiltinMethodKind::BlankRouteForm
            | BuiltinMethodKind::BlankActionForm
            | BuiltinMethodKind::ActionButton
            | BuiltinMethodKind::RouteAddress
            | BuiltinMethodKind::BrowserFields
    )
}

/// Whether native code draws this form call: a form builtin whose every
/// value native code can encode as public JSON. The driver's check asks
/// this before the code generator runs, so a value that cannot cross is
/// refused by name where it is used.
pub fn native_form_call(kind: BuiltinMethodKind, receiver: &IrExpr, args: &[IrExpr], types: &[corvid_ir::IrType]) -> bool {
    let values: &[IrExpr] = match kind {
        BuiltinMethodKind::RouteForm | BuiltinMethodKind::ActionForm | BuiltinMethodKind::ActionButton => args.get(..1).unwrap_or(&[]),
        BuiltinMethodKind::RouteAddress => args,
        BuiltinMethodKind::BrowserFields => std::slice::from_ref(receiver),
        _ => &[],
    };
    is_native_form_builtin(kind) && values.iter().all(|value| native_json_encodable_type(&value.ty, types))
}

/// One operand, lowered: its value, and whether it was made here and so
/// is released once the call has read it.
struct Operand {
    value: ClValue,
    owned: bool,
}

/// The lowering context every operand needs.
struct Lowering<'a> {
    current_return_ty: &'a Type,
    env: &'a HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &'a HashMap<DefId, FuncId>,
    runtime: &'a RuntimeFuncs,
}

impl Lowering<'_> {
    /// A `String` operand: the target, a label, a field's name.
    fn text(&self, builder: &mut FunctionBuilder, module: &mut ObjectModule, expr: &IrExpr) -> Result<Operand, CodegenError> {
        let (value, borrowed) = lower_container_maybe_borrowed(
            builder, expr, self.current_return_ty, self.env, self.func_ids_by_def, module, self.runtime,
        )?;
        Ok(Operand { value, owned: !borrowed })
    }

    /// A value the form holds, as its public JSON: a fresh String.
    fn json(&self, builder: &mut FunctionBuilder, module: &mut ObjectModule, expr: &IrExpr) -> Result<Operand, CodegenError> {
        let runtime = self.runtime;
        let text = if is_refcounted_type(&expr.ty) {
            let (value, borrowed) = lower_container_maybe_borrowed(
                builder, expr, self.current_return_ty, self.env, self.func_ids_by_def, module, runtime,
            )?;
            let text = lower_json_encode(builder, module, runtime, &expr.ty, value, expr.span)?;
            if !borrowed {
                emit_release(builder, module, runtime, value);
            }
            text
        } else {
            let value = lower_expr(builder, expr, self.current_return_ty, self.env, self.func_ids_by_def, module, runtime)?;
            lower_json_encode(builder, module, runtime, &expr.ty, value, expr.span)?
        };
        Ok(Operand { value: text, owned: true })
    }

    /// The decode plan of `ty`, which carries the declared types the
    /// drawing reads: its address and its length.
    fn plan(&self, builder: &mut FunctionBuilder, module: &mut ObjectModule, ty: &Type, span: Span) -> Result<(ClValue, ClValue), CodegenError> {
        let (plan, plan_len, _typeinfos) = json_plan(module, self.runtime, ty, span)?;
        let plan = module.declare_data_in_func(plan, builder.func);
        Ok((builder.ins().symbol_value(I64, plan), builder.ins().iconst(I64, plan_len)))
    }

    /// Call `func` with `args`, then release every operand made here.
    fn call(&self, builder: &mut FunctionBuilder, module: &mut ObjectModule, func: FuncId, args: &[ClValue], operands: &[Operand]) -> ClValue {
        let func = module.declare_func_in_func(func, builder.func);
        let call = builder.ins().call(func, args);
        let answer = builder.inst_results(call)[0];
        for operand in operands.iter().filter(|operand| operand.owned) {
            emit_release(builder, module, self.runtime, operand.value);
        }
        answer
    }
}

/// Lower one form builtin (see [`is_native_form_builtin`]).
#[allow(clippy::too_many_arguments)]
pub(in crate::lowering) fn lower_form_builtin(
    builder: &mut FunctionBuilder,
    expr: &IrExpr,
    kind: BuiltinMethodKind,
    receiver: &IrExpr,
    args: &[IrExpr],
    current_return_ty: &Type,
    env: &HashMap<LocalId, (Variable, clir::Type)>,
    func_ids_by_def: &HashMap<DefId, FuncId>,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
) -> Result<ClValue, CodegenError> {
    let lowering = Lowering { current_return_ty, env, func_ids_by_def, runtime };
    let forms = &runtime.forms;
    let malformed = || CodegenError::cranelift(format!("internal compiler error: a malformed `{kind:?}` call"), expr.span);
    match kind {
        // `form_for(target, initial, label)`, to a route or an action.
        BuiltinMethodKind::RouteForm | BuiltinMethodKind::ActionForm => {
            // After the two comes the form's number (`corvid_ir::form_number`),
            // which the form carries so a refused one keeps its button.
            let [initial, label, _number] = args else { return Err(malformed()) };
            let number = builder.ins().iconst(I64, i64::from(corvid_ir::form_number(kind, args).unwrap_or(0)));
            let target = lowering.text(builder, module, receiver)?;
            let value = lowering.json(builder, module, initial)?;
            let label = lowering.text(builder, module, label)?;
            let (plan, plan_len) = lowering.plan(builder, module, &initial.ty, initial.span)?;
            let func = if kind == BuiltinMethodKind::RouteForm { forms.route } else { forms.action };
            let operands = [target, label, value];
            Ok(lowering.call(builder, module, func, &[operands[0].value, operands[1].value, operands[2].value, plan, plan_len, number], &operands))
        }
        // `form_for(target, label)`: the record is a literal the lowering
        // of the call wrote, the input record the checker resolved.
        BuiltinMethodKind::BlankRouteForm | BuiltinMethodKind::BlankActionForm => {
            let [record, label, _number] = args else { return Err(malformed()) };
            let number = i64::from(corvid_ir::form_number(kind, args).unwrap_or(0));
            let IrExprKind::Literal(IrLiteral::Int(record)) = record.kind else { return Err(malformed()) };
            let record = Type::Struct(DefId(u32::try_from(record).map_err(|_| malformed())?));
            let target = lowering.text(builder, module, receiver)?;
            let label = lowering.text(builder, module, label)?;
            let (plan, plan_len) = lowering.plan(builder, module, &record, expr.span)?;
            let for_action = builder.ins().iconst(I64, i64::from(kind == BuiltinMethodKind::BlankActionForm));
            let number = builder.ins().iconst(I64, number);
            let operands = [target, label];
            Ok(lowering.call(builder, module, forms.blank, &[operands[0].value, operands[1].value, for_action, plan, plan_len, number], &operands))
        }
        // `button_for(action, value, label)`, with the field the value
        // travels in written by the lowering of the call.
        BuiltinMethodKind::ActionButton => {
            let [value, label, field] = args else { return Err(malformed()) };
            let path = lowering.text(builder, module, receiver)?;
            let json = lowering.json(builder, module, value)?;
            let label = lowering.text(builder, module, label)?;
            let field = lowering.text(builder, module, field)?;
            let (plan, plan_len) = lowering.plan(builder, module, &value.ty, value.span)?;
            let operands = [path, label, field, json];
            let words = [operands[0].value, operands[1].value, operands[2].value, operands[3].value, plan, plan_len];
            Ok(lowering.call(builder, module, forms.button, &words, &operands))
        }
        // `address_for(target, ...)`: each value with its plan, in three
        // arrays on the stack.
        BuiltinMethodKind::RouteAddress => {
            let target = lowering.text(builder, module, receiver)?;
            let mut operands = vec![target];
            let mut plans = Vec::with_capacity(args.len());
            for value in args {
                operands.push(lowering.json(builder, module, value)?);
                plans.push(lowering.plan(builder, module, &value.ty, value.span)?);
            }
            let bytes = u32::try_from(8 * args.len().max(1)).map_err(|_| malformed())?;
            let slots: Vec<_> = (0..3)
                .map(|_| builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, bytes, 3)))
                .collect();
            for (index, (value, (plan, plan_len))) in operands[1..].iter().zip(&plans).enumerate() {
                let offset = i32::try_from(8 * index).map_err(|_| malformed())?;
                builder.ins().stack_store(value.value, slots[0], offset);
                builder.ins().stack_store(*plan, slots[1], offset);
                builder.ins().stack_store(*plan_len, slots[2], offset);
            }
            let arrays: Vec<ClValue> = slots.iter().map(|slot| builder.ins().stack_addr(I64, *slot, 0)).collect();
            let count = builder.ins().iconst(I64, i64::try_from(args.len()).map_err(|_| malformed())?);
            let words = [operands[0].value, arrays[0], arrays[1], arrays[2], count];
            Ok(lowering.call(builder, module, forms.address, &words, &operands))
        }
        // The fields a page script reads: the runtime builds the map, in
        // the interpreter's order, through the map type's own plan.
        BuiltinMethodKind::BrowserFields => {
            let json = lowering.json(builder, module, receiver)?;
            let (plan, plan_len) = lowering.plan(builder, module, &receiver.ty, receiver.span)?;
            let (map_plan, map_plan_len, map_typeinfos) = json_plan(module, runtime, &expr.ty, expr.span)?;
            let map_plan = module.declare_data_in_func(map_plan, builder.func);
            let map_plan = builder.ins().symbol_value(I64, map_plan);
            let map_plan_len = builder.ins().iconst(I64, map_plan_len);
            let map_typeinfos = module.declare_data_in_func(map_typeinfos, builder.func);
            let map_typeinfos = builder.ins().symbol_value(I64, map_typeinfos);
            let words = [json.value, plan, plan_len, map_plan, map_plan_len, map_typeinfos];
            Ok(lowering.call(builder, module, forms.browser_fields, &words, &[json]))
        }
        _ => Err(malformed()),
    }
}
