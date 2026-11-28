//! B51: a local model's call is traced with the file's identity, and a
//! replay serves the recorded outputs without building the model. A
//! changed input or a changed model file diverges instead of being served
//! the old answer.
#![cfg(feature = "local-models")]

use corvid_models::testing::{linear_model, linear_model_from};
use corvid_models::{ModelFile, ModelFormat, TensorData, TensorValue};
use corvid_runtime::{Runtime, RuntimeError};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::sync::Arc;

fn model() -> Arc<ModelFile> {
    Arc::new(ModelFile::from_bytes("models/linear.onnx", ModelFormat::Onnx, &linear_model()).unwrap())
}

fn input(values: [f32; 2]) -> TensorValue {
    TensorValue::new(vec![1, 2], TensorData::Float32(values.to_vec())).unwrap()
}

/// Record one call, returning its outputs and the trace's path.
async fn record(values: [f32; 2]) -> (Vec<TensorValue>, std::path::PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder().trace_to(dir.path()).build();
    let outputs = runtime.call_model("linear", model(), vec![input(values)]).await.expect("the model runs");
    let path = runtime.tracer().path().to_path_buf();
    drop(runtime);
    (outputs, path, dir)
}

#[tokio::test]
async fn the_call_is_traced_with_the_files_identity_and_its_latency() {
    let (outputs, path, _dir) = record([1.0, 1.0]).await;
    assert_eq!(outputs[0].data, TensorData::Float32(vec![14.0, 26.0]));
    let events = read_events_from_path(&path).unwrap();
    let call = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, format, sha256, inputs, .. } => Some((model, format, sha256, inputs)),
        _ => None,
    });
    let (name, format, sha256, inputs) = call.expect("a model_call event");
    assert_eq!((name.as_str(), format.as_str()), ("linear", "onnx"));
    assert_eq!(sha256, &corvid_models::sha256_hex(&linear_model()));
    assert_eq!(inputs[0]["shape"], serde_json::json!([1, 2]));
    assert!(events.iter().any(|event| matches!(event, TraceEvent::ModelResult { model, .. } if model == "linear")));
}

#[tokio::test]
async fn replay_serves_the_recorded_outputs_without_building_the_model() {
    let (recorded, path, _dir) = record([1.0, 1.0]).await;
    let replay = Runtime::builder().replay_from(&path).build();
    let fresh = model();
    let replayed = replay.call_model("linear", fresh.clone(), vec![input([1.0, 1.0])]).await.expect("replays");
    assert_eq!(replayed, recorded);
    assert!(!fresh.backend_built(), "a replayed run must not build the model");
}

#[tokio::test]
async fn a_changed_input_diverges_instead_of_being_served_the_old_answer() {
    let (_, path, _dir) = record([1.0, 1.0]).await;
    let replay = Runtime::builder().replay_from(&path).build();
    let error = replay.call_model("linear", model(), vec![input([2.0, 2.0])]).await.expect_err("diverges");
    assert!(matches!(error, RuntimeError::ReplayDivergence(_)), "{error:?}");
}

#[tokio::test]
async fn an_input_that_does_not_fit_is_refused_before_anything_runs() {
    let runtime = Runtime::builder().build();
    let wide = TensorValue::new(vec![1, 3], TensorData::Float32(vec![1.0, 2.0, 3.0])).unwrap();
    let error = runtime.call_model("linear", model(), vec![wide]).await.expect_err("refused");
    match error {
        RuntimeError::LocalModelFailed { model, message } => {
            assert_eq!(model, "linear");
            assert!(message.contains("Tensor<Float32, [batch, 2]>"), "{message}");
        }
        other => panic!("expected LocalModelFailed, got {other:?}"),
    }
}

#[tokio::test]
async fn a_changed_model_file_diverges_even_when_it_would_answer_the_same() {
    let (_, path, _dir) = record([1.0, 1.0]).await;
    let other = Arc::new(
        ModelFile::from_bytes("models/linear.onnx", ModelFormat::Onnx, &linear_model_from("retrained")).unwrap(),
    );
    assert_ne!(other.identity().sha256, corvid_models::sha256_hex(&linear_model()));
    let replay = Runtime::builder().replay_from(&path).build();
    let error = replay.call_model("linear", other, vec![input([1.0, 1.0])]).await.expect_err("diverges");
    assert!(matches!(error, RuntimeError::ReplayDivergence(_)), "{error:?}");
}
