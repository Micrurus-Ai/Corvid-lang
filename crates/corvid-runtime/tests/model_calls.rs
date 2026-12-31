//! B51: a local model's call is traced with the file's identity, and a
//! replay serves the recorded outputs without building the model. A
//! changed input or a changed model file diverges instead of being served
//! the old answer.
#![cfg(feature = "local-models")]

use corvid_models::testing::{int64_identity_model, linear_model, linear_model_from};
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

/// A local model that answers with a number that is not finite gives an
/// unusable reply, an outage `try` can retry or catch, never a NaN or an
/// infinity in a program's `Float`. `3e38 * 1 + 3e38 * 3` is past the
/// largest `Float32`, so the linear model answers an infinity.
#[tokio::test]
async fn a_model_answer_that_is_not_finite_is_an_unusable_reply() {
    let runtime = Runtime::builder().build();
    let error = runtime.call_model("linear", model(), vec![input([3e38, 3e38])]).await.expect_err("unusable");
    assert_eq!(error.outage_kind(), Some(corvid_trace_schema::FailureKind::Unusable), "{error:?}");
    assert_eq!(
        error.to_string(),
        "model `linear`: its output 1 holds a number that is not finite at position 0, which no Float can hold"
    );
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

/// Codex's review: a browser reader's `JSON.parse` rounds an integer beyond
/// 2^53, so both trace events carry `Int64` values as text, and replay
/// gives back the exact value.
#[tokio::test]
async fn an_int64_beyond_2_pow_53_survives_both_trace_events_and_replay() {
    let big = (1i64 << 53) + 1;
    let model = Arc::new(ModelFile::from_bytes("models/ids.onnx", ModelFormat::Onnx, &int64_identity_model()).unwrap());
    let ids = TensorValue::new(vec![2], TensorData::Int64(vec![big, -big])).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder().trace_to(dir.path()).build();
    let out = runtime.call_model("ids", model.clone(), vec![ids.clone()]).await.expect("runs");
    assert_eq!(out[0].data, TensorData::Int64(vec![big, -big]));
    let path = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let text = std::fs::read_to_string(&path).unwrap();
    let mut seen = 0;
    for line in text.lines() {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        let tensors = match event["kind"].as_str() {
            Some("model_call") => &event["inputs"],
            Some("model_result") => &event["outputs"],
            _ => continue,
        };
        assert_eq!(tensors[0]["data"], serde_json::json!(["9007199254740993", "-9007199254740993"]), "{line}");
        seen += 1;
    }
    assert_eq!(seen, 2, "both model events carry the value as text");

    let replay = Runtime::builder().replay_from(&path).build();
    let fresh = Arc::new(ModelFile::from_bytes("models/ids.onnx", ModelFormat::Onnx, &int64_identity_model()).unwrap());
    let replayed = replay.call_model("ids", fresh, vec![ids]).await.expect("replays");
    assert_eq!(replayed[0].data, TensorData::Int64(vec![big, -big]));
}

/// Differential replay runs the model again: the same model gives the
/// recorded outputs and no divergence; a recording whose outputs differ
/// from what the model says now is reported, and the live outputs answer.
#[tokio::test]
async fn differential_replay_runs_the_model_and_reports_a_difference() {
    let (outputs, path, _dir) = record([1.0, 1.0]).await;
    let replay = Runtime::builder().differential_replay_from(&path, "mock-1").build();
    let live = replay.call_model("linear", model(), vec![input([1.0, 1.0])]).await.expect("runs live");
    assert_eq!(live, outputs);
    assert!(replay.replay_differential_report().unwrap().model_divergences.is_empty());

    // A recording that no longer matches what the model says.
    let text = std::fs::read_to_string(&path).unwrap();
    let edited: String = text
        .lines()
        .map(|line| if line.contains("\"model_result\"") { line.replace("14.0", "15.0") } else { line.to_string() })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, edited + "\n").unwrap();
    let replay = Runtime::builder().differential_replay_from(&path, "mock-1").build();
    let live = replay.call_model("linear", model(), vec![input([1.0, 1.0])]).await.expect("runs live");
    assert_eq!(live, outputs, "the live outputs answer");
    let report = replay.replay_differential_report().unwrap();
    assert_eq!(report.model_divergences.len(), 1, "{report:?}");
    assert_eq!(report.model_divergences[0].model, "linear");
}

/// Mutation replay serves edited outputs at the chosen step, checked
/// against the recorded result's shape, and never runs the model.
#[tokio::test]
async fn mutation_replay_serves_edited_outputs() {
    let (outputs, path, _dir) = record([1.0, 1.0]).await;
    let mut edited = outputs[0].to_json();
    edited["data"] = serde_json::json!([1.0, 2.0]);
    let replay = Runtime::builder().mutation_replay_from(&path, 1, serde_json::json!([edited])).build();
    let file = model();
    let served = replay.call_model("linear", file.clone(), vec![input([1.0, 1.0])]).await.expect("serves the edit");
    assert_eq!(served[0].data, TensorData::Float32(vec![1.0, 2.0]));
    assert!(!file.backend_built(), "mutation replay never runs the model");

    // A replacement that is not a list of outputs is refused.
    let refused = Runtime::builder().mutation_replay_from(&path, 1, serde_json::json!("not outputs")).build();
    assert!(refused.call_model("linear", model(), vec![input([1.0, 1.0])]).await.is_err());
}

/// A run that caught a model's unusable reply and went on replays: the
/// reply is recorded as the call's result, in place of the outputs JSON
/// cannot hold, and replay gives the call the same failure, so a `try`
/// takes the same path. The trace once held the call and no result, and
/// replay stopped at the next call.
#[tokio::test]
async fn a_caught_unusable_reply_is_recorded_and_replays() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder().trace_to(dir.path()).build();
    let unusable = runtime.call_model("linear", model(), vec![input([3e38, 3e38])]).await.expect_err("unusable");
    let recorded = runtime.call_model("linear", model(), vec![input([1.0, 1.0])]).await.expect("the next call runs");
    let path = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let events = read_events_from_path(&path).unwrap();
    let results: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            TraceEvent::ModelResult { outputs, unusable, .. } => Some((outputs.len(), unusable.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 2, "each call has its result: {events:?}");
    let (outputs, reply) = &results[0];
    assert_eq!(*outputs, 0);
    let reply = reply.as_ref().expect("the first reply was unusable");
    assert_eq!((reply.model.as_str(), reply.message.as_str()), ("linear", "its output 1 holds a number that is not finite at position 0, which no Float can hold"));
    assert!(results[1].1.is_none(), "a usable reply records no failure");

    let replay = Runtime::builder().replay_from(&path).build();
    let fresh = model();
    let again = replay.call_model("linear", fresh.clone(), vec![input([3e38, 3e38])]).await.expect_err("the same unusable reply");
    assert_eq!(again.to_string(), unusable.to_string());
    assert_eq!(again.outage_kind(), Some(corvid_trace_schema::FailureKind::Unusable));
    let replayed = replay.call_model("linear", fresh.clone(), vec![input([1.0, 1.0])]).await.expect("replays");
    assert_eq!(replayed, recorded);
    assert!(!fresh.backend_built(), "a replayed run must not build the model");
}

/// A usable reply is written as it always was, with no `unusable` key, and
/// a result written before the key existed reads as a usable one.
#[tokio::test]
async fn a_usable_reply_is_written_and_read_as_before() {
    let (_, path, _dir) = record([1.0, 1.0]).await;
    let text = std::fs::read_to_string(&path).unwrap();
    let line = text.lines().find(|line| line.contains("\"model_result\"")).expect("a model_result line");
    assert!(!line.contains("unusable"), "{line}");
    let old = r#"{"kind":"model_result","ts_ms":1,"run_id":"r","model":"linear","outputs":[{"element":"Float32","shape":[1,2],"data":[14.0,26.0]}],"latency_ms":3}"#;
    let event: TraceEvent = serde_json::from_str(old).unwrap();
    assert!(matches!(event, TraceEvent::ModelResult { unusable: None, ref outputs, .. } if outputs.len() == 1), "{event:?}");
}

/// A trace whose result says both that the reply was unusable and what it
/// was is refused, not read one way or the other.
#[tokio::test]
async fn a_result_that_records_both_outputs_and_an_unusable_reply_is_refused() {
    let (_, path, dir) = record([1.0, 1.0]).await;
    let text = std::fs::read_to_string(&path).unwrap();
    let edited: String = text
        .lines()
        .map(|line| {
            if line.contains("\"model_result\"") {
                let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
                event["unusable"] = serde_json::json!({ "model": "linear", "message": "said both" });
                event.to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let both = dir.path().join("both.jsonl");
    std::fs::write(&both, edited + "\n").unwrap();
    let replay = Runtime::builder().replay_from(&both).build();
    let error = replay.call_model("linear", model(), vec![input([1.0, 1.0])]).await.expect_err("refused");
    assert!(error.to_string().contains("records both outputs and an unusable reply"), "{error}");
}
