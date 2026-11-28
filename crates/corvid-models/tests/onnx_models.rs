//! B51 N1: an ONNX model's signature is read from the file, it runs
//! in-process with exact results, an input that does not fit is refused by
//! name, and its identity is the file's SHA-256. The model is built in the
//! test, so no file is downloaded or committed.
#![cfg(feature = "onnx")]

use corvid_models::{Dim, ElementType, ModelError, ModelFile, ModelFormat, TensorData, TensorValue};
use corvid_models::testing::{linear_model, two_input_model};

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

#[test]
fn inputs_that_share_a_named_dimension_must_agree_on_its_size() {
    let model = ModelFile::from_bytes("models/sum.onnx", ModelFormat::Onnx, &two_input_model()).unwrap();
    let one = TensorValue::new(vec![1, 2], TensorData::Float32(vec![1.0, 2.0])).unwrap();
    let two = TensorValue::new(vec![2, 2], TensorData::Float32(vec![1.0, 2.0, 3.0, 4.0])).unwrap();
    match model.run(&[one.clone(), two]) {
        Err(ModelError::InputMismatch { input, expected, got }) => {
            assert_eq!(input, "y");
            assert!(expected.contains("`batch` = 1") && expected.contains("`x`"), "{expected}");
            assert!(got.contains("`batch` = 2"), "{got}");
        }
        other => panic!("expected the batch sizes to be refused, got {other:?}"),
    }
    let out = model.run(&[one.clone(), one]).expect("equal batch sizes run");
    assert_eq!(out[0].data, TensorData::Float32(vec![2.0, 4.0]));
}
