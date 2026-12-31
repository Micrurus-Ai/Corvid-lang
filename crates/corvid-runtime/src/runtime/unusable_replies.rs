//! A model's reply that could not be used, recorded as the call's result.
//!
//! A local model, an embedder or a reranker that answers a number that is
//! not finite gives an unusable reply, an outage `try` catches or retries
//! (`local_model_errors`). JSON cannot hold such a number, so the call's
//! `model_result` records why the reply was unusable in place of its
//! outputs, and replay gives the call the same failure
//! (`replay::model_calls`). Without the record, a run that caught the
//! failure and went on could not be replayed: the trace held the call and
//! no result.

use super::Runtime;
use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use corvid_trace_schema::{TraceEvent, UnusableReply};

impl Runtime {
    /// `answered`, the outcome of the call traced as `label` that began
    /// at `started`; an unusable reply is recorded as its result first.
    pub(super) fn recording_an_unusable_reply<T>(&self, label: &str, started: std::time::Instant, answered: Result<T, RuntimeError>) -> Result<T, RuntimeError> {
        if let (true, Err(RuntimeError::LocalModelUnusable { model, message })) = (self.tracer.is_enabled(), &answered) {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.to_string(),
                outputs: Vec::new(),
                latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                unusable: Some(UnusableReply { model: model.clone(), message: message.clone() }),
            });
        }
        answered
    }
}
