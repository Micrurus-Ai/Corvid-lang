//! B51 N2: an imported tokenizer's `encode`, `decode` and `count` run
//! in-process, each traced as a model call named for its operation with
//! the file's identity, and a replay serves the recorded answer. A changed
//! input or a changed file diverges.
#![cfg(feature = "local-models")]

use corvid_models::testing::WORD_TOKENIZER;
use corvid_models::{TensorData, TensorValue, TokenizerFile, TokenizerOperation};
use corvid_runtime::{Runtime, RuntimeError, TokenizerInput, TokenizerOutput};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::sync::Arc;

fn tokenizer() -> Arc<TokenizerFile> {
    Arc::new(TokenizerFile::from_bytes("models/tokenizer.json", WORD_TOKENIZER.as_bytes()).unwrap())
}

fn text(text: &str) -> TokenizerInput {
    TokenizerInput::Text(text.to_string())
}

fn ids(values: Vec<i64>) -> TensorValue {
    let length = values.len() as u64;
    TensorValue::new(vec![length], TensorData::Int64(values)).unwrap()
}

#[tokio::test]
async fn encode_decode_and_count_answer_from_the_file() {
    let runtime = Runtime::builder().build();
    let encoded = runtime.call_tokenizer("tok", tokenizer(), TokenizerOperation::Encode, text("hello corvid world")).await.unwrap();
    assert_eq!(encoded, TokenizerOutput::Ids(ids(vec![1, 3, 2])));
    let counted = runtime.call_tokenizer("tok", tokenizer(), TokenizerOperation::Count, text("hello hello")).await.unwrap();
    assert_eq!(counted, TokenizerOutput::Count(2));
    let decoded =
        runtime.call_tokenizer("tok", tokenizer(), TokenizerOperation::Decode, TokenizerInput::Ids(ids(vec![1, 2]))).await.unwrap();
    assert_eq!(decoded, TokenizerOutput::Text("hello world".to_string()));
    let int32 = TensorValue::new(vec![1], TensorData::Int32(vec![3])).unwrap();
    let decoded = runtime.call_tokenizer("tok", tokenizer(), TokenizerOperation::Decode, TokenizerInput::Ids(int32)).await.unwrap();
    assert_eq!(decoded, TokenizerOutput::Text("corvid".to_string()));
}

#[tokio::test]
async fn decode_takes_one_sequence_and_refuses_a_batch() {
    let runtime = Runtime::builder().build();
    let batch = TensorValue::new(vec![2, 1], TensorData::Int64(vec![1, 2])).unwrap();
    let error =
        runtime.call_tokenizer("tok", tokenizer(), TokenizerOperation::Decode, TokenizerInput::Ids(batch)).await.expect_err("refused");
    match error {
        RuntimeError::LocalModelFailed { model, message } => {
            assert_eq!(model, "tok.decode");
            assert!(message.contains("one sequence"), "{message}");
        }
        other => panic!("expected LocalModelFailed, got {other:?}"),
    }
}

/// Record one `count`, returning the trace's path.
async fn record_count(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let runtime = Runtime::builder().trace_to(dir.path()).build();
    runtime.call_tokenizer("tok", tokenizer(), TokenizerOperation::Count, text("hello world")).await.unwrap();
    let path = runtime.tracer().path().to_path_buf();
    drop(runtime);
    path
}

#[tokio::test]
async fn each_operation_is_traced_by_name_with_the_files_identity() {
    let dir = tempfile::tempdir().unwrap();
    let events = read_events_from_path(&record_count(&dir).await).unwrap();
    let call = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, format, sha256, inputs, .. } => Some((model, format, sha256, inputs)),
        _ => None,
    });
    let (name, format, sha256, inputs) = call.expect("a model_call event");
    assert_eq!((name.as_str(), format.as_str()), ("tok.count", "tokenizer"));
    assert_eq!(sha256, &corvid_models::sha256_hex(WORD_TOKENIZER.as_bytes()));
    assert_eq!(inputs, &vec![serde_json::json!("hello world")]);
    let result = events.iter().find_map(|event| match event {
        TraceEvent::ModelResult { model, outputs, .. } if model == "tok.count" => Some(outputs),
        _ => None,
    });
    assert_eq!(result, Some(&vec![serde_json::json!(2)]));
}

#[tokio::test]
async fn replay_serves_the_recorded_answer_and_a_changed_input_or_file_diverges() {
    let dir = tempfile::tempdir().unwrap();
    let path = record_count(&dir).await;

    let replay = Runtime::builder().replay_from(&path).build();
    let served = replay.call_tokenizer("tok", tokenizer(), TokenizerOperation::Count, text("hello world")).await.unwrap();
    assert_eq!(served, TokenizerOutput::Count(2));

    let replay = Runtime::builder().replay_from(&path).build();
    let error = replay.call_tokenizer("tok", tokenizer(), TokenizerOperation::Count, text("hello")).await.expect_err("diverges");
    assert!(matches!(error, RuntimeError::ReplayDivergence(_)), "{error:?}");

    let changed = WORD_TOKENIZER.replace("\"corvid\": 3", "\"corvid\": 3, \"raven\": 4");
    let other = Arc::new(TokenizerFile::from_bytes("models/tokenizer.json", changed.as_bytes()).unwrap());
    let replay = Runtime::builder().replay_from(&path).build();
    let error = replay.call_tokenizer("tok", other, TokenizerOperation::Count, text("hello world")).await.expect_err("diverges");
    assert!(matches!(error, RuntimeError::ReplayDivergence(_)), "{error:?}");
}
