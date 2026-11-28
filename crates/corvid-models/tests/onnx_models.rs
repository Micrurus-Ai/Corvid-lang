//! B51 N1: an ONNX model's signature is read from the file, it runs
//! in-process with exact results, an input that does not fit is refused by
//! name, and its identity is the file's SHA-256. The model is built in the
//! test, so no file is downloaded or committed.
#![cfg(feature = "onnx")]

use corvid_models::{Dim, ElementType, ModelError, ModelFile, ModelFormat, TensorData, TensorValue};
use prost::Message;
use corvid_models::onnx_proto as pb;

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
fn linear_model() -> Vec<u8> {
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

fn open() -> ModelFile {
    ModelFile::from_bytes("models/linear.onnx", ModelFormat::Onnx, &linear_model()).expect("the model opens")
}

#[test]
fn the_signature_is_read_from_the_file_without_the_weights() {
    let model = open();
    let signature = model.signature();
    assert_eq!(signature.inputs.len(), 1, "weights listed as inputs are not inputs: {signature:?}");
    let x = &signature.inputs[0];
    assert_eq!((x.name.as_str(), x.element), ("x", ElementType::Float32));
    assert_eq!(x.shape, vec![Dim::Named("batch".to_string()), Dim::Fixed(2)]);
    assert_eq!(x.type_text(), "Tensor<Float32, [batch, 2]>");
    assert_eq!(signature.outputs[0].type_text(), "Tensor<Float32, [batch, 2]>");
}

#[test]
fn it_runs_in_process_with_exact_results_for_any_batch() {
    let model = open();
    let one = TensorValue::new(vec![1, 2], TensorData::Float32(vec![1.0, 1.0])).unwrap();
    let out = model.run(&[one]).expect("runs");
    assert_eq!(out[0].shape, vec![1, 2]);
    assert_eq!(out[0].data, TensorData::Float32(vec![14.0, 26.0]));

    // An open dimension takes any size; a plan is built for each shape.
    let two = TensorValue::new(vec![2, 2], TensorData::Float32(vec![1.0, 0.0, 0.0, 1.0])).unwrap();
    let out = model.run(&[two]).expect("runs with batch 2");
    assert_eq!(out[0].data, TensorData::Float32(vec![11.0, 22.0, 13.0, 24.0]));
}

#[test]
fn an_input_that_does_not_fit_is_refused_by_name_before_the_model_runs() {
    let model = open();
    let wrong_width = TensorValue::new(vec![1, 3], TensorData::Float32(vec![1.0, 2.0, 3.0])).unwrap();
    match model.run(&[wrong_width]) {
        Err(ModelError::InputMismatch { input, expected, got }) => {
            assert_eq!(input, "x");
            assert_eq!(expected, "Tensor<Float32, [batch, 2]>");
            assert!(got.contains("[1, 3]"), "{got}");
        }
        other => panic!("expected an input mismatch, got {other:?}"),
    }
    let wrong_type = TensorValue::new(vec![1, 2], TensorData::Int64(vec![1, 2])).unwrap();
    assert!(matches!(model.run(&[wrong_type]), Err(ModelError::InputMismatch { .. })));
}

#[test]
fn the_identity_is_the_files_sha256() {
    let model = open();
    let identity = model.identity();
    assert_eq!(identity.path, "models/linear.onnx");
    assert_eq!(identity.format, ModelFormat::Onnx);
    assert_eq!(identity.sha256, corvid_models::sha256_hex(&linear_model()));
    assert_eq!(identity.sha256.len(), 64);
}

#[test]
fn a_file_that_is_not_a_model_is_refused() {
    assert!(matches!(
        ModelFile::from_bytes("models/broken.onnx", ModelFormat::Onnx, b"not a model"),
        Err(ModelError::Invalid { .. })
    ));
}
