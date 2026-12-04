//! Tensor methods on the interpreter (B51): building a tensor from a list
//! and a shape, and reading its shape and elements back. The element type
//! is named by the constructor, so a `Float` narrowed to `Float32` is
//! written in the source; an `Int` beyond `Int32` is refused, never wrapped.

use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{ListValue, Value};
use corvid_ast::Span;
use corvid_models::{ElementType, TensorItems, TensorValue};
use corvid_types::BuiltinMethodKind;
use std::sync::Arc;

pub(super) fn eval_tensor_method(
    kind: BuiltinMethodKind,
    receiver: &Value,
    args: &[Value],
    span: Span,
) -> Result<Value, InterpError> {
    use BuiltinMethodKind::*;
    let failed = |message: String| InterpError::new(InterpErrorKind::Other(message), span);
    match (kind, receiver) {
        (TensorShape, Value::Tensor(t)) => Ok(Value::List(ListValue::new(t.sizes().map_err(failed)?.into_iter().map(Value::Int)))),
        (TensorToList | EmbeddingValues, Value::Tensor(t)) => Ok(Value::List(ListValue::new(match t.items() {
            TensorItems::Floats(v) => v.into_iter().map(Value::Float).collect::<Vec<_>>(),
            TensorItems::Ints(v) => v.into_iter().map(Value::Int).collect(),
            TensorItems::Bools(v) => v.into_iter().map(Value::Bool).collect(),
        }))),
        (_, Value::List(values)) if kind.tensor_constructor_element().is_some() => {
            let element = kind.tensor_constructor_element().expect("checked to be a constructor above");
            let shape = match args.first() {
                Some(Value::List(dims)) => dims
                    .iter_cloned()
                    .into_iter()
                    .map(|dim| match dim {
                        Value::Int(n) => Ok(n),
                        other => Err(failed(format!("a tensor dimension is an Int, not a `{}`", other.type_name()))),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                _ => return Err(failed("a tensor needs its shape as a list of sizes".into())),
            };
            // The list's items as Corvid holds them; the narrowing and its
            // refusals are `TensorValue::build`'s, shared with native code.
            let held = values.iter_cloned();
            let wrong = |item: &Value| failed(format!("a tensor of {} holds a `{}`", element.name(), item.type_name()));
            let items = match element {
                ElementType::Float32 | ElementType::Float64 => TensorItems::Floats(
                    held.iter().map(|item| match item { Value::Float(x) => Ok(*x), Value::Int(n) => Ok(*n as f64), _ => Err(wrong(item)) }).collect::<Result<_, _>>()?,
                ),
                ElementType::Int64 | ElementType::Int32 => TensorItems::Ints(
                    held.iter().map(|item| match item { Value::Int(n) => Ok(*n), _ => Err(wrong(item)) }).collect::<Result<_, _>>()?,
                ),
                ElementType::Bool => TensorItems::Bools(
                    held.iter().map(|item| match item { Value::Bool(b) => Ok(*b), _ => Err(wrong(item)) }).collect::<Result<_, _>>()?,
                ),
            };
            TensorValue::build(element, items, &shape).map(|t| Value::Tensor(Arc::new(t))).map_err(failed)
        }
        (kind, other) => Err(failed(format!("`{kind:?}` cannot be applied to a `{}`", other.type_name()))),
    }
}
