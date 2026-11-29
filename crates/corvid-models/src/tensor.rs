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
                    .map(|x| x.as_f64().map(|x| x as f32).filter(|x| x.is_finite()).ok_or_else(bad))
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

#[cfg(test)]
mod tests {
    use super::*;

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
