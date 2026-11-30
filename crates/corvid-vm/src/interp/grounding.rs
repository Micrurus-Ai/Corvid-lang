use crate::value::Value;
use corvid_ir::{IrPrompt, IrTool};

/// True when a tool's declared effect row produces grounded values.
/// Reads the IR's pre-computed `produces_grounded` bit, which the
/// IR lowering sets from `corvid_types::effects::effect_row_is_grounded`
/// — the single source of truth (literal `retrieval` effect or any
/// effect whose `data` dimension resolves to `grounded`).
pub(super) fn tool_has_retrieval_effect(tool: &IrTool) -> bool {
    tool.produces_grounded
}

pub(super) fn maybe_ground_tool_result(
    tool: &IrTool,
    callee_name: &str,
    value: Value,
    types: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ir::IrType>,
) -> Value {
    if !tool.produces_grounded {
        return value;
    }
    if matches!(value, Value::Grounded(_)) {
        return value;
    }

    let chain = crate::ProvenanceChain::with_retrieval(callee_name, corvid_runtime::now_ms());
    // Each item a grounded result holds is grounded by the retrieval, not the
    // whole list (provenance through collections).
    if holds_grounded_below_top(&tool.return_ty) {
        return match &tool.return_ty {
            corvid_types::Type::Grounded(_) => ground_at(value, &tool.return_ty, &chain, types),
            other => ground_at(value, other, &chain, types),
        };
    }
    Value::Grounded(crate::value::GroundedValue::new(value, chain))
}

/// Wrap a prompt's non-stream result in `Value::Grounded` when the
/// prompt's effect row carries `data: grounded`. Mirror of
/// `maybe_ground_tool_result` for prompts — without this, the
/// typechecker promises `Grounded<T>` for a `data: grounded` prompt
/// (Design X, slice 2b) but the runtime delivers a plain `T`, and
/// the slice-7b `UnwrapGrounded` IR node fails the strip at runtime.
pub(super) fn maybe_ground_prompt_result(
    prompt: &IrPrompt,
    callee_name: &str,
    value: Value,
) -> Value {
    if !prompt.produces_grounded {
        return value;
    }
    if matches!(value, Value::Grounded(_)) {
        return value;
    }

    let chain = crate::ProvenanceChain::with_retrieval(callee_name, corvid_runtime::now_ms());
    Value::Grounded(crate::value::GroundedValue::new(value, chain))
}

/// `ty` with every `Grounded<T>` below its top replaced by `T`: the shape a
/// tool's or a model's answer is read as, before each value at a
/// `Grounded` position is given its sources (provenance through
/// collections). The top stays as it is; a whole-result `Grounded` is
/// wrapped by the caller as before.
pub(super) fn plain_shape(ty: &corvid_types::Type) -> corvid_types::Type {
    let mut plain = ty.clone();
    match &mut plain {
        corvid_types::Type::Grounded(inner) => {
            **inner = plain_shape(inner);
        }
        other => {
            other.replace_within(&mut |ty| match ty {
                corvid_types::Type::Grounded(inner) => {
                    *ty = plain_shape(inner);
                    true
                }
                _ => false,
            });
        }
    }
    plain
}

/// Whether `ty` holds `Grounded` below its top, as `List<Grounded<String>>`
/// does.
pub(super) fn holds_grounded_below_top(ty: &corvid_types::Type) -> bool {
    match ty {
        corvid_types::Type::Grounded(inner) => inner.mentions(&|ty| matches!(ty, corvid_types::Type::Grounded(_))),
        other => other.mentions(&|ty| matches!(ty, corvid_types::Type::Grounded(_))),
    }
}

/// `value`, read in [`plain_shape`] of `ty`, with each value at a
/// `Grounded` position of `ty` grounded by `chain`: in a list, an option,
/// a result, or a declared record's fields.
pub(super) fn ground_at(
    value: Value,
    ty: &corvid_types::Type,
    chain: &crate::ProvenanceChain,
    types: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ir::IrType>,
) -> Value {
    use corvid_types::Type;
    match (ty, value) {
        (Type::Grounded(inner), value) => {
            let inner_value = ground_at(value, inner, chain, types);
            Value::Grounded(crate::value::GroundedValue::new(inner_value, chain.clone()))
        }
        (Type::List(item), Value::List(list)) => {
            Value::List(crate::value::ListValue::new(list.iter_cloned().into_iter().map(|value| ground_at(value, item, chain, types))))
        }
        (Type::Option(inner), Value::OptionSome(value)) => {
            Value::OptionSome(crate::value::BoxedValue::new(ground_at(value.get(), inner, chain, types)))
        }
        (Type::Result(ok, _), Value::ResultOk(value)) => Value::ResultOk(crate::value::BoxedValue::new(ground_at(value.get(), ok, chain, types))),
        (Type::Result(_, err), Value::ResultErr(value)) => {
            Value::ResultErr(crate::value::BoxedValue::new(ground_at(value.get(), err, chain, types)))
        }
        (Type::Struct(id), Value::Struct(record)) => match types.get(id) {
            Some(decl) if decl.fields.iter().any(|field| field.ty.mentions(&|ty| matches!(ty, Type::Grounded(_)))) => {
                let fields = record.with_fields(|fields| {
                    fields
                        .iter()
                        .map(|(name, value)| {
                            let field_ty = decl.fields.iter().find(|field| &field.name == name).map(|field| &field.ty);
                            let value = match field_ty {
                                Some(field_ty) => ground_at(value.clone(), field_ty, chain, types),
                                None => value.clone(),
                            };
                            (name.clone(), value)
                        })
                        .collect::<Vec<_>>()
                });
                Value::Struct(crate::value::StructValue::new(record.type_id(), record.type_name(), fields))
            }
            _ => Value::Struct(record),
        },
        (_, value) => value,
    }
}
