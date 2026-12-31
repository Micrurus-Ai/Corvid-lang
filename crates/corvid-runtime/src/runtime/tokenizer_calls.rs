//! Using an imported tokenizer (B51 N2): `encode`, `decode` and `count`
//! run in-process, and each is traced as a model call named for its
//! operation (`tok.count`), with the file's SHA-256. A replay is served the
//! recorded answer, so a run that branches on a count replays the same
//! branch even if the file has changed since.

use super::Runtime;
use crate::replay::ReplayedModelCall;
use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use corvid_models::{TensorData, TensorValue, TokenizerFile, TokenizerOperation};
use corvid_trace_schema::TraceEvent;
use std::sync::Arc;

/// What a tokenizer operation is given.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenizerInput {
    /// For `encode` and `count`.
    Text(String),
    /// For `decode`: one sequence of ids, a one-dimensional `Int64` or
    /// `Int32` tensor.
    Ids(TensorValue),
}

/// What a tokenizer operation answers.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenizerOutput {
    /// `encode`: the ids, a one-dimensional `Int64` tensor.
    Ids(TensorValue),
    /// `decode`.
    Text(String),
    /// `count`.
    Count(i64),
}

impl TokenizerInput {
    fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Text(text) => serde_json::Value::String(text.clone()),
            Self::Ids(ids) => ids.to_json(),
        }
    }
}

impl TokenizerOutput {
    fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Ids(ids) => ids.to_json(),
            Self::Text(text) => serde_json::Value::String(text.clone()),
            Self::Count(count) => serde_json::Value::from(*count),
        }
    }

    fn from_json(operation: TokenizerOperation, value: &serde_json::Value) -> Result<Self, String> {
        match operation {
            TokenizerOperation::Encode => TensorValue::from_json(value).map(Self::Ids),
            TokenizerOperation::Decode => {
                value.as_str().map(|text| Self::Text(text.to_string())).ok_or_else(|| "a recorded decode is not text".to_string())
            }
            TokenizerOperation::Count => {
                value.as_i64().map(Self::Count).ok_or_else(|| "a recorded count is not a whole number".to_string())
            }
        }
    }
}

impl Runtime {
    /// Run `operation` of the tokenizer `file`, named `tokenizer` in the
    /// program, on `input`.
    pub async fn call_tokenizer(
        &self,
        tokenizer: &str,
        file: Arc<TokenizerFile>,
        operation: TokenizerOperation,
        input: TokenizerInput,
    ) -> Result<TokenizerOutput, RuntimeError> {
        let label = format!("{tokenizer}.{}", operation.name());
        let failed = |message: String| RuntimeError::LocalModelFailed { model: label.clone(), message };
        let identity = file.identity().clone();
        let recorded_input = vec![input.to_json()];
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                format: identity.format.name().to_string(),
                sha256: identity.sha256.clone(),
                inputs: recorded_input.clone(),
                backend: None,
            });
        }
        let started = std::time::Instant::now();
        let output = match self.replay_source()? {
            None => run(&file, operation, input).map_err(failed)?,
            Some(replay) => match replay.replay_model_call(&label, &identity.sha256, &recorded_input)? {
                ReplayedModelCall::Served(recorded) => {
                    let [answer] = recorded.as_slice() else {
                        return Err(failed(format!("the recorded call has {} answers, not one", recorded.len())));
                    };
                    TokenizerOutput::from_json(operation, answer).map_err(failed)?
                }
                // Differential replay asks the tokenizer again and keeps its
                // answer, noting where it differs from the recording.
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let live = run(&file, operation, input).map_err(failed)?;
                    replay.compare_model_outputs(step, &label, recorded, vec![live.to_json()]);
                    live
                }
            },
        };
        let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label,
                outputs: vec![output.to_json()],
                latency_ms,
                unusable: None,
            });
        }
        Ok(output)
    }
}

fn run(file: &TokenizerFile, operation: TokenizerOperation, input: TokenizerInput) -> Result<TokenizerOutput, String> {
    match (operation, input) {
        (TokenizerOperation::Encode, TokenizerInput::Text(text)) => {
            let ids = file.encode(&text).map_err(|error| error.to_string())?;
            let length = u64::try_from(ids.len()).map_err(|_| "the text has more tokens than can be counted".to_string())?;
            TensorValue::new(vec![length], TensorData::Int64(ids)).map(TokenizerOutput::Ids)
        }
        (TokenizerOperation::Count, TokenizerInput::Text(text)) => {
            let count = file.count(&text).map_err(|error| error.to_string())?;
            i64::try_from(count).map(TokenizerOutput::Count).map_err(|_| "the text has more tokens than an Int holds".to_string())
        }
        (TokenizerOperation::Decode, TokenizerInput::Ids(ids)) => {
            if ids.shape.len() != 1 {
                return Err(format!("`decode` takes one sequence of ids, but was given a tensor of shape {:?}", ids.shape));
            }
            let ids: Vec<i64> = match &ids.data {
                TensorData::Int64(ids) => ids.clone(),
                TensorData::Int32(ids) => ids.iter().map(|id| i64::from(*id)).collect(),
                _ => return Err("`decode` takes Int64 or Int32 token ids".to_string()),
            };
            file.decode(&ids).map(TokenizerOutput::Text).map_err(|error| error.to_string())
        }
        (operation, _) => Err(format!("`{}` was given the wrong kind of input", operation.name())),
    }
}
