//! Calling a local model file (B51). The inputs are checked against the
//! model's signature, the call and its result are traced with the file's
//! identity and the measured latency, and a replayed run is served the
//! recorded outputs without building the model.

use super::paid_calls::PaidCall;
use super::Runtime;
use crate::replay::ReplayedModelCall;
use crate::tracing::now_ms;
use corvid_models::{ModelFile, TensorValue};
use crate::errors::RuntimeError;
use corvid_trace_schema::TraceEvent;
use std::sync::Arc;

impl Runtime {
    /// Run `file`, named `model` in the program, on `inputs`.
    pub async fn call_model(
        &self,
        model: &str,
        file: Arc<ModelFile>,
        inputs: Vec<TensorValue>,
    ) -> Result<Vec<TensorValue>, RuntimeError> {
        let failed = |message: String| RuntimeError::LocalModelFailed { model: model.to_string(), message };
        file.check_inputs(&inputs).map_err(|error| failed(error.to_string()))?;
        let identity = file.identity().clone();
        let recorded_inputs: Vec<serde_json::Value> = inputs.iter().map(TensorValue::to_json).collect();
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: model.to_string(),
                format: identity.format.name().to_string(),
                sha256: identity.sha256.clone(),
                inputs: recorded_inputs.clone(),
                backend: file.backend_label(),
            });
        }
        let started = std::time::Instant::now();
        // A model runs on the CPU for as long as it takes, so it runs off
        // the async thread.
        let run_live = || async {
            let running = file.clone();
            let inputs = inputs.clone();
            let produced = tokio::task::spawn_blocking(move || running.run(&inputs))
                .await
                .map_err(|error| failed(format!("the model's run was interrupted: {error}")))?
                .map_err(|error| failed(error.to_string()))?;
            // A NaN or an infinity has no place in a program's `Float`: the
            // reply is unusable, and `try` can ask again.
            if let Some((output, position)) = first_number_not_finite(&produced) {
                return Err(RuntimeError::LocalModelUnusable {
                    model: model.to_string(),
                    message: format!(
                        "its output {} holds a number that is not finite at position {position}, which no Float can hold",
                        output + 1
                    ),
                });
            }
            Ok::<Vec<serde_json::Value>, RuntimeError>(produced.iter().map(TensorValue::to_json).collect())
        };
        let answered: Result<Vec<serde_json::Value>, RuntimeError> = async { Ok(match self.replay_source()? {
            // In a durable job, outputs an earlier attempt computed are
            // served from the job's journal, and the model is not run.
            None => self.paid_once(PaidCall::LocalModel, model, &identity.sha256, &recorded_inputs, |outputs: &Vec<serde_json::Value>| Some(outputs.clone()), Ok, run_live).await?,
            Some(replay) => match replay.replay_model_call(model, &identity.sha256, &recorded_inputs)? {
                ReplayedModelCall::Served(outputs) => outputs,
                // Differential replay runs the model again and keeps what it
                // says now, noting where it differs from the recording.
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let live = run_live().await?;
                    replay.compare_model_outputs(step, model, recorded, live.clone());
                    live
                }
            },
        }) }
        .await;
        let outputs = self.recording_an_unusable_reply(model, started, answered)?;
        let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: model.to_string(),
                outputs: outputs.clone(),
                latency_ms,
                unusable: None,
            });
        }
        outputs
            .iter()
            .map(|output| TensorValue::from_json(output).map_err(|error| failed(format!("a recorded output is not a tensor: {error}"))))
            .collect()
    }
}

/// The first output, counted from 0, holding a `Float` element that is NaN
/// or an infinity, and that element's position in it.
fn first_number_not_finite(outputs: &[TensorValue]) -> Option<(usize, usize)> {
    outputs.iter().enumerate().find_map(|(output, tensor)| {
        let position = match &tensor.data {
            corvid_models::TensorData::Float32(values) => values.iter().position(|x| !x.is_finite()),
            corvid_models::TensorData::Float64(values) => values.iter().position(|x| !x.is_finite()),
            _ => None,
        };
        position.map(|position| (output, position))
    })
}

impl Runtime {
    /// Make the GGUF language model the program imports as `name` a model
    /// its prompts can route to (B51 N3), replacing one of the same name.
    pub fn register_local_language_model(&self, name: &str, file: Arc<corvid_models::GgufFile>, imported_by: Option<&std::path::Path>) {
        self.llms.register_local(Arc::new(crate::llm::local_model::LocalLanguageModel::new(name, file, imported_by.map(Into::into))));
    }

    /// Make the model the program declares as `name`, served by `provider`
    /// as `model_id`, a model its prompts can route to (embeddings E1). The
    /// checker has held `provider` to the providers Corvid calls.
    pub fn register_declared_model(&self, name: &str, provider: &str, model_id: &str) {
        let Some(provider) = crate::llm::providers::provider_named(provider) else { return };
        let target = self.llms.adapter_named(provider.adapter_name);
        self.llms.register_local(Arc::new(crate::llm::declared_model::DeclaredModel::new(name, model_id, provider, target)));
    }
}
