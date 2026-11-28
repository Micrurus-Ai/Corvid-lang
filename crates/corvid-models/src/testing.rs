//! Tiny ONNX models built in code, for tests in this crate and the
//! runtime: no model file is downloaded or committed. Not for programs.

use crate::onnx_proto as pb;
use prost::Message;

fn value_info(name: &str, dims: &[Option<i64>]) -> pb::ValueInfoProto {
    use pb::tensor_shape_proto::{dimension::Value, Dimension};
    let dim = dims
        .iter()
        .map(|d| Dimension {
            value: Some(match d {
                Some(n) => Value::DimValue(*n),
                None => Value::DimParam("batch".to_string()),
            }),
            ..Default::default()
        })
        .collect();
    pb::ValueInfoProto {
        name: name.to_string(),
        r#type: Some(pb::TypeProto {
            value: Some(pb::type_proto::Value::TensorType(pb::type_proto::Tensor {
                elem_type: 1,
                shape: Some(pb::TensorShapeProto { dim }),
            })),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn weights(name: &str, dims: &[i64], values: &[f32]) -> pb::TensorProto {
    pb::TensorProto { name: name.to_string(), dims: dims.to_vec(), data_type: 1, float_data: values.to_vec(), ..Default::default() }
}

fn node(op: &str, inputs: &[&str], output: &str) -> pb::NodeProto {
    pb::NodeProto {
        op_type: op.to_string(),
        input: inputs.iter().map(|s| s.to_string()).collect(),
        output: vec![output.to_string()],
        ..Default::default()
    }
}

/// `Y = X·W + B` for `X: [batch, 2]`, `W = [[1, 2], [3, 4]]`, `B = [10, 20]`.
/// `W` and `B` are also listed as graph inputs, as older files do, so the
/// signature must leave them out.
/// [`linear_model`] with another producer name: the same graph and
/// weights, so the same outputs, in a file whose bytes and SHA-256 differ.
pub fn linear_model_from(producer: &str) -> Vec<u8> {
    let mut model = pb::ModelProto::decode(linear_model().as_slice()).expect("the test model decodes");
    model.producer_name = producer.to_string();
    model.encode_to_vec()
}

pub fn linear_model() -> Vec<u8> {
    let graph = pb::GraphProto {
        name: "linear".to_string(),
        node: vec![node("MatMul", &["x", "w"], "xw"), node("Add", &["xw", "b"], "y")],
        initializer: vec![weights("w", &[2, 2], &[1.0, 2.0, 3.0, 4.0]), weights("b", &[2], &[10.0, 20.0])],
        input: vec![value_info("x", &[None, Some(2)]), value_info("w", &[Some(2), Some(2)]), value_info("b", &[Some(2)])],
        output: vec![value_info("y", &[None, Some(2)])],
        ..Default::default()
    };
    let model = pb::ModelProto {
        ir_version: 7,
        opset_import: vec![pb::OperatorSetIdProto { domain: String::new(), version: 13 }],
        graph: Some(graph),
        ..Default::default()
    };
    model.encode_to_vec()
}

