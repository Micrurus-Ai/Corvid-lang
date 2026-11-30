//! Tensor methods on the interpreter (B51): building a tensor from a list
//! and a shape, and reading its shape and elements back. The element type
//! is named by the constructor, so a `Float` narrowed to `Float32` is
//! written in the source; an `Int` beyond `Int32` is refused, never wrapped.

use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{ListValue, Value};
use corvid_ast::Span;
use corvid_models::{TensorData, TensorValue};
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
        (TensorShape, Value::Tensor(t)) => Ok(Value::List(ListValue::new(
            t.shape.iter().map(|d| i64::try_from(*d).map(Value::Int).map_err(|_| failed("a tensor dimension exceeds the Int range".into()))).collect::<Result<Vec<_>, _>>()?,
        ))),
        (TensorToList | EmbeddingValues, Value::Tensor(t)) => Ok(Value::List(ListValue::new(match &t.data {
            TensorData::Float32(v) => v.iter().map(|x| Value::Float(f64::from(*x))).collect::<Vec<_>>(),
            TensorData::Float64(v) => v.iter().map(|x| Value::Float(*x)).collect(),
            TensorData::Int64(v) => v.iter().map(|x| Value::Int(*x)).collect(),
            TensorData::Int32(v) => v.iter().map(|x| Value::Int(i64::from(*x))).collect(),
            TensorData::Bool(v) => v.iter().map(|x| Value::Bool(*x)).collect(),
        }))),
        (_, Value::List(values)) if kind.tensor_constructor_element().is_some() => {
            let shape = match args.first() {
                Some(Value::List(dims)) => dims
                    .iter_cloned()
                    .into_iter()
                    .map(|dim| match dim {
                        Value::Int(n) if n >= 0 => Ok(n as u64),
                        Value::Int(n) => Err(failed(format!("a tensor dimension cannot be negative, but one is {n}"))),
                        other => Err(failed(format!("a tensor dimension is an Int, not a `{}`", other.type_name()))),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                _ => return Err(failed("a tensor needs its shape as a list of sizes".into())),
            };
            let items = values.iter_cloned();
            let wrong = |item: &Value, want: &str| failed(format!("a tensor of {want} holds a `{}`", item.type_name()));
            let data = match kind {
                TensorFromFloat32 => TensorData::Float32(
                    items.iter().map(|item| match item { Value::Float(x) => Ok(*x as f32), Value::Int(n) => Ok(*n as f32), _ => Err(wrong(item, "Float32")) }).collect::<Result<_, _>>()?,
                ),
                TensorFromFloat64 => TensorData::Float64(
                    items.iter().map(|item| match item { Value::Float(x) => Ok(*x), Value::Int(n) => Ok(*n as f64), _ => Err(wrong(item, "Float64")) }).collect::<Result<_, _>>()?,
                ),
                TensorFromInt64 => TensorData::Int64(
                    items.iter().map(|item| match item { Value::Int(n) => Ok(*n), _ => Err(wrong(item, "Int64")) }).collect::<Result<_, _>>()?,
                ),
                TensorFromInt32 => TensorData::Int32(
                    items
                        .iter()
                        .map(|item| match item {
                            Value::Int(n) => i32::try_from(*n).map_err(|_| failed(format!("{n} does not fit in an Int32 tensor"))),
                            _ => Err(wrong(item, "Int32")),
                        })
                        .collect::<Result<_, _>>()?,
                ),
                TensorFromBool => TensorData::Bool(
                    items.iter().map(|item| match item { Value::Bool(b) => Ok(*b), _ => Err(wrong(item, "Bool")) }).collect::<Result<_, _>>()?,
                ),
                _ => unreachable!("checked to be a constructor above"),
            };
            TensorValue::new(shape, data).map(|t| Value::Tensor(Arc::new(t))).map_err(failed)
        }
        (kind, other) => Err(failed(format!("`{kind:?}` cannot be applied to a `{}`", other.type_name()))),
    }
}
