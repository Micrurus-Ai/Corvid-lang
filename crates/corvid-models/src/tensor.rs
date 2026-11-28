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
