//! Replaying a local model's call (B51): the recorded outputs are served
//! from the trace, so a replayed run never builds or runs the model. The
//! call must match its recording by model, file hash and inputs, so a
//! changed model file or a changed input diverges instead of being served
//! the old answer.

use super::{display_step, ReplayMode, ReplaySource};
use super::ReplayDivergence;
use crate::errors::RuntimeError;
use corvid_trace_schema::TraceEvent;

/// What a replay does with a local model's call.
#[derive(Debug, Clone, PartialEq)]
pub enum ReplayedModelCall {
    /// Answer with these outputs: the recording's, or in mutation replay
    /// the edited ones at the chosen step.
    Served(Vec<serde_json::Value>),
    /// Differential replay: run the model and compare its outputs with the
    /// recording's through [`ReplaySource::compare_model_outputs`].
    CompareLive { step: usize, recorded: Vec<serde_json::Value> },
}

impl ReplaySource {
    pub fn replay_model_call(
        &self,
        model: &str,
        sha256: &str,
        inputs: &[serde_json::Value],
    ) -> Result<ReplayedModelCall, RuntimeError> {
        let described = format!("model={model} sha256={sha256} inputs={}", serde_json::Value::Array(inputs.to_vec()));
        let mutation_step = match &self.mode {
            ReplayMode::Mutation(mutation) => Some(mutation.next_step()),
            _ => None,
        };
        let mut cursor = self.cursor.lock().unwrap();
        let recorded_call = cursor
            .expect_next(
                &self.events,
                |event| {
                    matches!(
                        event,
                        TraceEvent::ModelCall { model: m, sha256: h, inputs: i, .. }
                            if m == model && h == sha256 && i.as_slice() == inputs
                    )
                },
                "model_call",
                described.clone(),
            )
            .map_err(RuntimeError::ReplayDivergence)?;
        let step = display_step(cursor.next_event_step(&self.events));
        let recorded_result = cursor.next_event(&self.events);
        let TraceEvent::ModelResult { model: m, outputs, unusable, .. } = &recorded_result else {
            return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                step: step.saturating_sub(1),
                expected: recorded_result,
                got_kind: "model_result",
                got_description: described,
            }));
        };
        if m != model {
            return Err(RuntimeError::ReplayDivergence(ReplayDivergence {
                step: step.saturating_sub(1),
                expected: recorded_result.clone(),
                got_kind: "model_result",
                got_description: described,
            }));
        }
        // A result is its outputs or why there were none, never both: a
        // trace that says both is refused, not read one way or the other.
        if unusable.is_some() && !outputs.is_empty() {
            return Err(RuntimeError::LocalModelFailed {
                model: model.to_string(),
                message: "the trace records both outputs and an unusable reply for this call".to_string(),
            });
        }
        match (&self.mode, unusable) {
            (ReplayMode::Mutation(mutation), _) if mutation_step == Some(mutation.step_1based) => {
                super::mutation_validate::mutated_model_outputs(mutation, &recorded_call, &recorded_result)
                    .map(ReplayedModelCall::Served)
            }
            // Differential replay runs the model again, which may answer
            // usably now; the recording had no outputs to compare with.
            (ReplayMode::Differential { .. }, _) => Ok(ReplayedModelCall::CompareLive { step, recorded: outputs.clone() }),
            // The recorded reply was unusable: the call gets it again.
            (_, Some(reply)) => Err(RuntimeError::LocalModelUnusable { model: reply.model.clone(), message: reply.message.clone() }),
            (ReplayMode::Substitute | ReplayMode::Mutation(_), None) => Ok(ReplayedModelCall::Served(outputs.clone())),
        }
    }

    /// Differential replay: keep a divergence when the model's outputs now
    /// differ from the recording's, as a prompt's answer does. The live
    /// outputs are compared, and kept, with the environment's secrets
    /// replaced: the form the record holds them in.
    pub fn compare_model_outputs(&self, step: usize, model: &str, recorded: Vec<serde_json::Value>, live: Vec<serde_json::Value>) {
        let live = self.redaction.redact_args(live);
        if recorded != live {
            if let ReplayMode::Differential { report, .. } = &self.mode {
                report.lock().unwrap().model_divergences.push(super::differential::ModelDivergence {
                    step,
                    model: model.to_string(),
                    recorded,
                    live,
                });
            }
        }
    }

    /// The recorded result of a streamed model call, `transcribe`: the
    /// call must come next, and its result, recorded when the stream
    /// ended, is read from wherever it lies ahead, past the events of the
    /// loop that read the stream.
    pub fn replay_model_stream(
        &self,
        model: &str,
        sha256: &str,
        inputs: &[serde_json::Value],
    ) -> Result<ReplayedModelCall, RuntimeError> {
        let described = format!("model={model} sha256={sha256} inputs={}", serde_json::Value::Array(inputs.to_vec()));
        let mutation_step = match &self.mode {
            ReplayMode::Mutation(mutation) => Some(mutation.next_step()),
            _ => None,
        };
        let mut cursor = self.cursor.lock().unwrap();
        let step = display_step(cursor.next_event_step(&self.events));
        let recorded_call = cursor
            .expect_next(
                &self.events,
                |event| {
                    matches!(
                        event,
                        TraceEvent::ModelCall { model: m, sha256: h, inputs: i, .. }
                            if m == model && h == sha256 && i.as_slice() == inputs
                    )
                },
                "model_call",
                described.clone(),
            )
            .map_err(RuntimeError::ReplayDivergence)?;
        let recorded_result = match cursor.take_ahead(&self.events, |event| matches!(event, TraceEvent::ModelResult { model: m, .. } if m == model)) {
            Some(result) => result,
            None => {
                return Err(RuntimeError::LocalModelFailed {
                    model: model.to_string(),
                    message: "the trace holds the call but not its result".to_string(),
                })
            }
        };
        let TraceEvent::ModelResult { outputs, .. } = &recorded_result else { unreachable!("matched above") };
        match &self.mode {
            ReplayMode::Substitute => Ok(ReplayedModelCall::Served(outputs.clone())),
            ReplayMode::Differential { .. } => Ok(ReplayedModelCall::CompareLive { step, recorded: outputs.clone() }),
            ReplayMode::Mutation(mutation) if mutation_step == Some(mutation.step_1based) => {
                super::mutation_validate::mutated_model_outputs(mutation, &recorded_call, &recorded_result)
                    .map(ReplayedModelCall::Served)
            }
            ReplayMode::Mutation(_) => Ok(ReplayedModelCall::Served(outputs.clone())),
        }
    }
}
