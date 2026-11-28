//! ONNX models through tract, pure Rust. The signature is read from the
//! file's graph exactly as declared (an open dimension keeps its name);
//! a runnable plan is built for each distinct set of input shapes and kept.

use crate::signature::{Dim, ElementType, ModelSignature, TensorSpec};
use crate::tensor::{TensorData, TensorValue};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tract_onnx::pb;
use tract_onnx::prelude::*;

type Plan = Arc<TypedRunnableModel<TypedModel>>;

/// The signature read from an ONNX file, without building the model.
pub(crate) fn read_signature(bytes: &[u8]) -> Result<ModelSignature, String> {
    let proto = tract_onnx::onnx().proto_model_for_read(&mut &*bytes).map_err(|error| error.to_string())?;
    signature_of(&proto)
}

pub(crate) struct OnnxModel {
    model: InferenceModel,
    plans: Mutex<HashMap<Vec<Vec<u64>>, Plan>>,
}

impl std::fmt::Debug for OnnxModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnnxModel").finish_non_exhaustive()
    }
}

impl OnnxModel {
    /// Build the model from its file, for running.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let onnx = tract_onnx::onnx();
        let proto = onnx.proto_model_for_read(&mut &*bytes).map_err(|error| error.to_string())?;
        let model = onnx.model_for_proto_model(&proto).map_err(|error| error.to_string())?;
        Ok(OnnxModel { model, plans: Mutex::new(HashMap::new()) })
    }

    pub(crate) fn run(&self, inputs: &[TensorValue]) -> Result<Vec<TensorValue>, String> {
        let shapes: Vec<Vec<u64>> = inputs.iter().map(|input| input.shape.clone()).collect();
        let plan = self.plan_for(&shapes, inputs)?;
        let tensors: TVec<TValue> =
            inputs.iter().map(to_tract).collect::<Result<Vec<_>, _>>()?.into_iter().map(TValue::from).collect();
        let outputs = plan.run(tensors).map_err(|error| error.to_string())?;
        outputs.iter().map(|output| from_tract(output)).collect()
    }

    fn plan_for(&self, shapes: &[Vec<u64>], inputs: &[TensorValue]) -> Result<Plan, String> {
        let mut plans = self.plans.lock().map_err(|_| "the model's plan cache was poisoned".to_string())?;
        if let Some(plan) = plans.get(shapes) {
            return Ok(plan.clone());
        }
        let mut model = self.model.clone();
        for (index, input) in inputs.iter().enumerate() {
            let shape: Vec<usize> = input.shape.iter().map(|d| *d as usize).collect();
            let fact = InferenceFact::dt_shape(datum_type(input.element()), shape);
            model = model.with_input_fact(index, fact).map_err(|error| error.to_string())?;
        }
        let plan: Plan = Arc::new(
            model
                .into_optimized()
                .and_then(|model| model.into_runnable())
                .map_err(|error| error.to_string())?,
        );
        plans.insert(shapes.to_vec(), plan.clone());
        Ok(plan)
    }
}

/// The graph's declared inputs (less the weights, which older files list
/// as inputs too) and outputs.
fn signature_of(proto: &pb::ModelProto) -> Result<ModelSignature, String> {
    let graph = proto.graph.as_ref().ok_or("the file has no graph")?;
    let weights: std::collections::HashSet<&str> = graph.initializer.iter().map(|t| t.name.as_str()).collect();
    let inputs = graph
        .input
        .iter()
        .filter(|input| !weights.contains(input.name.as_str()))
        .map(spec_of)
        .collect::<Result<Vec<_>, _>>()?;
    let outputs = graph.output.iter().map(spec_of).collect::<Result<Vec<_>, _>>()?;
    Ok(ModelSignature { inputs, outputs })
}

fn spec_of(value: &pb::ValueInfoProto) -> Result<TensorSpec, String> {
    let Some(pb::type_proto::Value::TensorType(tensor)) = value.r#type.as_ref().and_then(|t| t.value.as_ref()) else {
        return Err(format!("`{}` is not a tensor; only tensor inputs and outputs are read", value.name));
    };
    let element = match tensor.elem_type {
        1 => ElementType::Float32,
        6 => ElementType::Int32,
        7 => ElementType::Int64,
        9 => ElementType::Bool,
        11 => ElementType::Float64,
        other => return Err(format!("`{}` has ONNX element type {other}, which Corvid does not read yet", value.name)),
    };
    let shape = tensor
        .shape
        .as_ref()
        .map(|shape| {
            shape
                .dim
                .iter()
                .map(|dim| match &dim.value {
                    Some(pb::tensor_shape_proto::dimension::Value::DimValue(n)) if *n >= 0 => Dim::Fixed(*n as u64),
                    Some(pb::tensor_shape_proto::dimension::Value::DimParam(name)) if !name.is_empty() => {
                        Dim::Named(name.clone())
                    }
                    _ => Dim::Named("?".to_string()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(TensorSpec { name: value.name.clone(), element, shape })
}

fn datum_type(element: ElementType) -> DatumType {
    match element {
        ElementType::Float32 => f32::datum_type(),
        ElementType::Float64 => f64::datum_type(),
        ElementType::Int64 => i64::datum_type(),
        ElementType::Int32 => i32::datum_type(),
        ElementType::Bool => bool::datum_type(),
    }
}

fn to_tract(value: &TensorValue) -> Result<Tensor, String> {
    let shape: Vec<usize> = value.shape.iter().map(|d| *d as usize).collect();
    let tensor = match &value.data {
        TensorData::Float32(v) => Tensor::from_shape(&shape, v),
        TensorData::Float64(v) => Tensor::from_shape(&shape, v),
        TensorData::Int64(v) => Tensor::from_shape(&shape, v),
        TensorData::Int32(v) => Tensor::from_shape(&shape, v),
        TensorData::Bool(v) => Tensor::from_shape(&shape, v),
    };
    tensor.map_err(|error| error.to_string())
}

fn from_tract(tensor: &Tensor) -> Result<TensorValue, String> {
    let shape: Vec<u64> = tensor.shape().iter().map(|d| *d as u64).collect();
    let data = match tensor.datum_type() {
        t if t == f32::datum_type() => TensorData::Float32(tensor.as_slice::<f32>().map_err(|e| e.to_string())?.to_vec()),
        t if t == f64::datum_type() => TensorData::Float64(tensor.as_slice::<f64>().map_err(|e| e.to_string())?.to_vec()),
        t if t == i64::datum_type() => TensorData::Int64(tensor.as_slice::<i64>().map_err(|e| e.to_string())?.to_vec()),
        t if t == i32::datum_type() => TensorData::Int32(tensor.as_slice::<i32>().map_err(|e| e.to_string())?.to_vec()),
        t if t == bool::datum_type() => TensorData::Bool(tensor.as_slice::<bool>().map_err(|e| e.to_string())?.to_vec()),
        other => return Err(format!("the model produced element type {other:?}, which Corvid does not read yet")),
    };
    TensorValue::new(shape, data)
}
