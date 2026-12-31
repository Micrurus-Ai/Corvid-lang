//! `ranker.rerank(query, items, text)` with an imported cross-encoder (AI
//! breadth B4): each item's text is scored against the query in-process.
//!
//! The call is a `model_call` named `ranker.rerank` with the model folder's
//! SHA-256, the query and the texts; then one `model_result` with a score
//! per text. A replay serves the recorded scores without reading the model;
//! another query, other texts, or a changed model diverges. Ordering the
//! items by score is the program's side, so a run and its replay order alike.

use std::sync::Arc;

use corvid_models::RerankerModel;
use corvid_trace_schema::TraceEvent;

use super::local_model_errors::local_model_error;
use super::paid_calls::PaidCall;
use super::Runtime;
use crate::errors::RuntimeError;
use crate::replay::ReplayedModelCall;
use crate::tracing::now_ms;

impl Runtime {
    /// Score each of `texts` against `query` with the cross-encoder `file`,
    /// named `model` in the program: one score per text, in their order.
    pub async fn rerank(&self, model: &str, file: Arc<RerankerModel>, query: &str, texts: Vec<String>) -> Result<Vec<f64>, RuntimeError> {
        let label = format!("{model}.rerank");
        let failed = |message: String| RuntimeError::LocalModelFailed { model: label.clone(), message };
        let identity = file.identity().clone();
        let inputs = vec![serde_json::json!({ "query": query, "texts": texts })];
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                format: identity.format.name().to_string(),
                sha256: identity.sha256.clone(),
                inputs: inputs.clone(),
                backend: None,
            });
        }
        let started = std::time::Instant::now();
        let live = || {
            let file = file.clone();
            let query = query.to_string();
            let texts = texts.clone();
            let label = label.clone();
            async move {
                tokio::task::spawn_blocking(move || file.score(&query, &texts))
                    .await
                    .map_err(|error| RuntimeError::LocalModelFailed { model: label.clone(), message: error.to_string() })?
                    .map(|scores| scores.into_iter().map(f64::from).collect::<Vec<_>>())
                    // A score that is not finite is an unusable reply `try` catches.
                    .map_err(|error| local_model_error(label, error))
            }
        };
        let read = |recorded: &serde_json::Value| -> Result<Vec<f64>, RuntimeError> {
            recorded
                .get("scores")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| failed("the recorded answer holds no scores".to_string()))?
                .iter()
                .map(|score| score.as_f64().ok_or_else(|| failed("a recorded score is not a number".to_string())))
                .collect()
        };
        let read_one = |recorded: Vec<serde_json::Value>| {
            let [answer] = recorded.as_slice() else {
                return Err(failed(format!("the recorded call has {} answers, not one", recorded.len())));
            };
            read(answer)
        };
        let answered = async { Ok(match self.replay_source()? {
            // In a durable job, scores an earlier attempt computed are
            // served from the job's journal, and the model is not run.
            None => {
                let recorded_as = |scores: &Vec<f64>| Some(vec![serde_json::json!({ "scores": scores })]);
                self.paid_once(PaidCall::Rerank, &label, &identity.sha256, &inputs, recorded_as, read_one, live).await?
            }
            Some(replay) => match replay.replay_model_call(&label, &identity.sha256, &inputs)? {
                ReplayedModelCall::Served(recorded) => read_one(recorded)?,
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let fresh = live().await?;
                    replay.compare_model_outputs(step, &label, recorded, vec![serde_json::json!({ "scores": fresh })]);
                    fresh
                }
            },
        }) }
        .await;
        let scores = self.recording_an_unusable_reply(&label, started, answered)?;
        if scores.len() != texts.len() {
            return Err(failed(format!("{} scores for {} texts", scores.len(), texts.len())));
        }
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label,
                outputs: vec![serde_json::json!({ "scores": scores })],
                latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                unusable: None,
            });
        }
        Ok(scores)
    }
}
