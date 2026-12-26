//! A tensor's value: its element type, its shape, and its elements in
//! row-major order.

use crate::signature::ElementType;

#[derive(Debug, Clone, PartialEq)]
pub enum TensorData {
    Float32(Vec<f32>),
    Float64(Vec<f64>),
    Int64(Vec<i64>),
    Int32(Vec<i32>),
    Bool(Vec<bool>),
}

/// A tensor's elements as Corvid holds them, before they are narrowed to
/// the tensor's element type or after they are widened back.
#[derive(Debug, Clone, PartialEq)]
pub enum TensorItems {
    Floats(Vec<f64>),
    Ints(Vec<i64>),
    Bools(Vec<bool>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TensorValue {
    pub shape: Vec<u64>,
    pub data: TensorData,
}

impl TensorValue {
    /// A tensor of `shape` holding `data`, or why the two do not fit.
    pub fn new(shape: Vec<u64>, data: TensorData) -> Result<Self, String> {
        let expected = shape.iter().try_fold(1u64, |acc, dim| acc.checked_mul(*dim));
        let Some(expected) = expected else {
            return Err(format!("a tensor of shape {shape:?} has more elements than can be counted"));
        };
        let len = data.len() as u64;
        if len != expected {
            return Err(format!("a tensor of shape {shape:?} holds {expected} elements, but {len} were given"));
        }
        Ok(TensorValue { shape, data })
    }

    pub fn element(&self) -> ElementType {
        self.data.element()
    }

    /// `Tensor.float32(values, shape)` and the other constructors: a tensor
    /// of `element` from the items as Corvid holds them and the sizes as
    /// written. The one implementation of the constructors' rules, for the
    /// interpreter and native code alike: a negative size is refused, a
    /// `Float` narrows to the nearest `Float32` and one past its range is
    /// refused ([`float32_of`]), and an `Int` beyond `Int32` is refused,
    /// never wrapped.
    pub fn build(element: ElementType, items: TensorItems, shape: &[i64]) -> Result<Self, String> {
        let shape = shape
            .iter()
            .map(|dim| u64::try_from(*dim).map_err(|_| format!("a tensor dimension cannot be negative, but one is {dim}")))
            .collect::<Result<Vec<_>, _>>()?;
        let wrong = |want: ElementType, held: &str| format!("a tensor of {} holds a `{held}`", want.name());
        let data = match (element, items) {
            (ElementType::Float32, TensorItems::Floats(v)) => TensorData::Float32(v.into_iter().map(float32_of).collect::<Result<_, _>>()?),
            (ElementType::Float32, TensorItems::Ints(v)) => TensorData::Float32(v.into_iter().map(|n| n as f32).collect()),
            (ElementType::Float64, TensorItems::Floats(v)) => TensorData::Float64(v),
            (ElementType::Float64, TensorItems::Ints(v)) => TensorData::Float64(v.into_iter().map(|n| n as f64).collect()),
            (ElementType::Int64, TensorItems::Ints(v)) => TensorData::Int64(v),
            (ElementType::Int32, TensorItems::Ints(v)) => TensorData::Int32(
                v.into_iter().map(|n| i32::try_from(n).map_err(|_| format!("{n} does not fit in an Int32 tensor"))).collect::<Result<_, _>>()?,
            ),
            (ElementType::Bool, TensorItems::Bools(v)) => TensorData::Bool(v),
            (want, TensorItems::Floats(_)) => return Err(wrong(want, "Float")),
            (want, TensorItems::Ints(_)) => return Err(wrong(want, "Int")),
            (want, TensorItems::Bools(_)) => return Err(wrong(want, "Bool")),
        };
        TensorValue::new(shape, data)
    }

    /// `tensor.to_list()`: the elements as Corvid holds them.
    pub fn items(&self) -> TensorItems {
        match &self.data {
            TensorData::Float32(v) => TensorItems::Floats(v.iter().map(|x| f64::from(*x)).collect()),
            TensorData::Float64(v) => TensorItems::Floats(v.clone()),
            TensorData::Int64(v) => TensorItems::Ints(v.clone()),
            TensorData::Int32(v) => TensorItems::Ints(v.iter().map(|x| i64::from(*x)).collect()),
            TensorData::Bool(v) => TensorItems::Bools(v.clone()),
        }
    }

    /// `tensor.shape()`: the sizes as `Int`s.
    pub fn sizes(&self) -> Result<Vec<i64>, String> {
        self.shape.iter().map(|d| i64::try_from(*d).map_err(|_| "a tensor dimension exceeds the Int range".to_string())).collect()
    }

    /// The tensor as a trace records it: `{"element", "shape", "data"}`.
    /// A `Float32` element widens to JSON's number exactly and narrows back
    /// to the same value, so a replayed tensor is the recorded one, bit for
    /// bit. An `Int64` element is written as a decimal string: a JavaScript
    /// reader's `JSON.parse` rounds any number beyond 2^53, so a string is
    /// the only form every reader takes losslessly.
    pub fn to_json(&self) -> serde_json::Value {
        let data = match &self.data {
            TensorData::Float32(v) => serde_json::json!(v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()),
            TensorData::Float64(v) => serde_json::json!(v),
            TensorData::Int64(v) => serde_json::json!(v.iter().map(i64::to_string).collect::<Vec<_>>()),
            TensorData::Int32(v) => serde_json::json!(v),
            TensorData::Bool(v) => serde_json::json!(v),
        };
        serde_json::json!({ "element": self.element().name(), "shape": self.shape, "data": data })
    }

    /// The JSON Schema of [`Self::to_json`]'s form for an `element`
    /// tensor, so a model asked for one is told exactly this shape.
    pub fn json_schema(element: ElementType) -> serde_json::Value {
        let item = match element {
            ElementType::Float32 | ElementType::Float64 => serde_json::json!({ "type": "number" }),
            ElementType::Int32 => serde_json::json!({ "type": "integer" }),
            // As text: a JavaScript reader rounds an integer beyond 2^53.
            ElementType::Int64 => serde_json::json!({ "type": "string", "pattern": "^-?[0-9]+$" }),
            ElementType::Bool => serde_json::json!({ "type": "boolean" }),
        };
        serde_json::json!({
            "type": "object",
            "properties": {
                "element": { "const": element.name() },
                "shape": { "type": "array", "items": { "type": "integer", "minimum": 0 } },
                "data": { "type": "array", "items": item },
            },
            "required": ["element", "shape", "data"],
            "additionalProperties": false,
        })
    }

    /// The tensor a trace recorded, or why the record is not one.
    pub fn from_json(value: &serde_json::Value) -> Result<Self, String> {
        let element = value.get("element").and_then(|e| e.as_str()).ok_or("a tensor's JSON has no `element`")?;
        let shape: Vec<u64> = value
            .get("shape")
            .and_then(|s| s.as_array())
            .ok_or("a tensor's JSON has no `shape`")?
            .iter()
            .map(|d| d.as_u64().ok_or("a tensor's shape holds a value that is not a size"))
            .collect::<Result<_, _>>()?;
        let items = value.get("data").and_then(|d| d.as_array()).ok_or("a tensor's JSON has no `data`")?;
        let bad = || format!("a `{element}` tensor holds a value of another type");
        let data = match element {
            "Float32" => TensorData::Float32(
                // Rounded to the nearest `Float32`, as the element type says;
                // a number past its range is refused, never made infinite.
                items
                    .iter()
                    .map(|x| float32_of(x.as_f64().ok_or_else(bad)?))
                    .collect::<Result<_, _>>()?,
            ),
            "Float64" => TensorData::Float64(items.iter().map(|x| x.as_f64().ok_or_else(bad)).collect::<Result<_, _>>()?),
            // A decimal string, as traces write it, or a plain number, as
            // traces recorded before 2026-11-28 did, so they still replay.
            "Int64" => TensorData::Int64(
                items
                    .iter()
                    .map(|x| match x {
                        serde_json::Value::String(text) => text.parse::<i64>().ok(),
                        other => other.as_i64(),
                    }.ok_or_else(bad))
                    .collect::<Result<_, _>>()?,
            ),
            "Int32" => TensorData::Int32(
                items
                    .iter()
                    .map(|x| x.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(bad))
                    .collect::<Result<_, _>>()?,
            ),
            "Bool" => TensorData::Bool(items.iter().map(|x| x.as_bool().ok_or_else(bad)).collect::<Result<_, _>>()?),
            other => return Err(format!("a tensor's element `{other}` is not one Corvid reads")),
        };
        TensorValue::new(shape, data)
    }
}

/// A tensor as a person reads it: its type, then its elements in order,
/// as in `Tensor<Float32, [1, 2]> [14, 26]`.
impl std::fmt::Display for TensorValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shape: Vec<crate::signature::Dim> = self.shape.iter().map(|d| crate::signature::Dim::Fixed(*d)).collect();
        let items: Vec<String> = match &self.data {
            TensorData::Float32(v) => v.iter().map(|x| x.to_string()).collect(),
            TensorData::Float64(v) => v.iter().map(|x| x.to_string()).collect(),
            TensorData::Int64(v) => v.iter().map(|x| x.to_string()).collect(),
            TensorData::Int32(v) => v.iter().map(|x| x.to_string()).collect(),
            TensorData::Bool(v) => v.iter().map(|x| x.to_string()).collect(),
        };
        write!(f, "{} [{}]", crate::signature::tensor_type_text(self.element(), &shape), items.join(", "))
    }
}

impl TensorData {
    pub fn len(&self) -> usize {
        match self {
            TensorData::Float32(v) => v.len(),
            TensorData::Float64(v) => v.len(),
            TensorData::Int64(v) => v.len(),
            TensorData::Int32(v) => v.len(),
            TensorData::Bool(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn element(&self) -> ElementType {
        match self {
            TensorData::Float32(_) => ElementType::Float32,
            TensorData::Float64(_) => ElementType::Float64,
            TensorData::Int64(_) => ElementType::Int64,
            TensorData::Int32(_) => ElementType::Int32,
            TensorData::Bool(_) => ElementType::Bool,
        }
    }
}

/// A `Float` as a `Float32`: the nearest `Float32`, or the words a run
/// stops with when the value is too large in magnitude for one. The one
/// way a `Float` becomes a `Float32`, for `Tensor.float32` on both engines,
/// a tensor read back from a trace and a model's or an embedding service's
/// numbers alike.
///
/// A `Float` is always finite, and so is every `Float32` Corvid holds: a
/// value that rounds past the largest `Float32` is refused, as `Float`
/// arithmetic that overflows is (`corvid_ast::float_arith`), never made an
/// infinity. A value too small for a `Float32` rounds to the nearest one,
/// a subnormal or `0.0`, as in other languages.
pub fn float32_of(value: f64) -> Result<f32, String> {
    let narrowed = value as f32;
    if narrowed.is_finite() {
        Ok(narrowed)
    } else if value.is_finite() {
        Err(format!("Float overflow: `{value:?}` does not fit in a Float32 (the largest is {:?})", f32::MAX))
    } else {
        Err(format!("a Float that is not a finite number: `{value:?}`"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_float_past_the_largest_float32_is_refused_and_a_tiny_one_rounds() {
        assert_eq!(float32_of(3.0e38), Ok(3.0e38_f32));
        assert_eq!(float32_of(-3.0e38), Ok(-3.0e38_f32));
        assert_eq!(float32_of(f64::from(f32::MAX)), Ok(f32::MAX));
        assert_eq!(float32_of(1e39), Err("Float overflow: `1e39` does not fit in a Float32 (the largest is 3.4028235e38)".to_string()));
        assert_eq!(float32_of(-1e39), Err("Float overflow: `-1e39` does not fit in a Float32 (the largest is 3.4028235e38)".to_string()));
        assert_eq!(float32_of(1e-50), Ok(0.0));
        assert_eq!(float32_of(1e-40), Ok(1e-40_f32), "a subnormal Float32 is kept");
        assert!(float32_of(f64::NAN).is_err());
        let err = TensorValue::build(ElementType::Float32, TensorItems::Floats(vec![1.0, 1e39]), &[2]).unwrap_err();
        assert!(err.starts_with("Float overflow: `1e39`"), "{err}");
        let traced = serde_json::json!({ "element": "Float32", "shape": [1], "data": [1e39] });
        assert!(TensorValue::from_json(&traced).unwrap_err().starts_with("Float overflow"));
    }

    /// The constructors' rules, shared by the interpreter and native code.
    #[test]
    fn a_tensor_is_built_by_the_constructors_rules() {
        let floats = TensorValue::build(ElementType::Float32, TensorItems::Floats(vec![1.5, 2.0]), &[1, 2]).unwrap();
        assert_eq!(floats.data, TensorData::Float32(vec![1.5, 2.0]));
        assert_eq!(floats.sizes().unwrap(), vec![1, 2]);
        assert_eq!(floats.items(), TensorItems::Floats(vec![1.5, 2.0]));
        let empty = TensorValue::build(ElementType::Bool, TensorItems::Bools(vec![]), &[0]).unwrap();
        assert_eq!(empty.items(), TensorItems::Bools(vec![]));
        let err = TensorValue::build(ElementType::Int32, TensorItems::Ints(vec![1 << 40]), &[1]).unwrap_err();
        assert_eq!(err, format!("{} does not fit in an Int32 tensor", 1i64 << 40));
        let err = TensorValue::build(ElementType::Int64, TensorItems::Ints(vec![1]), &[-1]).unwrap_err();
        assert_eq!(err, "a tensor dimension cannot be negative, but one is -1");
        let err = TensorValue::build(ElementType::Int64, TensorItems::Floats(vec![1.0]), &[1]).unwrap_err();
        assert_eq!(err, "a tensor of Int64 holds a `Float`");
        let err = TensorValue::build(ElementType::Float64, TensorItems::Floats(vec![1.0]), &[2]).unwrap_err();
        assert!(err.contains("holds 2 elements, but 1 were given"), "{err}");
    }

    #[test]
    fn a_tensor_survives_its_trace_record_exactly() {
        for value in [
            TensorValue::new(vec![1, 3], TensorData::Float32(vec![0.1, -2.5, 1e-7])).unwrap(),
            TensorValue::new(vec![2], TensorData::Float64(vec![0.1, 1e300])).unwrap(),
            TensorValue::new(vec![2], TensorData::Int64(vec![i64::MIN, i64::MAX])).unwrap(),
            TensorValue::new(vec![1], TensorData::Int32(vec![-7])).unwrap(),
            TensorValue::new(vec![2], TensorData::Bool(vec![true, false])).unwrap(),
        ] {
            assert_eq!(TensorValue::from_json(&value.to_json()).unwrap(), value);
        }
    }

    #[test]
    fn an_int64_beyond_2_pow_53_is_written_as_text_a_browser_cannot_round() {
        let big = (1i64 << 53) + 1;
        let value = TensorValue::new(vec![2], TensorData::Int64(vec![big, -big])).unwrap();
        let json = value.to_json();
        assert_eq!(json["data"], serde_json::json!(["9007199254740993", "-9007199254740993"]));
        // Through a reader that keeps only what f64 can hold, as
        // JavaScript's JSON.parse does, the text survives and a number
        // would not.
        let as_js_number = big as f64 as i64;
        assert_ne!(as_js_number, big, "the test value must be one f64 rounds");
        assert_eq!(TensorValue::from_json(&json).unwrap(), value);
    }

    #[test]
    fn an_int64_recorded_as_a_number_before_still_replays() {
        let old = serde_json::json!({ "element": "Int64", "shape": [2], "data": [7, -3] });
        assert_eq!(TensorValue::from_json(&old).unwrap().data, TensorData::Int64(vec![7, -3]));
    }

    #[test]
    fn a_shape_and_data_that_disagree_are_refused() {
        assert!(TensorValue::new(vec![2, 2], TensorData::Float32(vec![1.0])).is_err());
        let wrong = serde_json::json!({ "element": "Int32", "shape": [1], "data": [1.5] });
        assert!(TensorValue::from_json(&wrong).is_err());
    }
}
