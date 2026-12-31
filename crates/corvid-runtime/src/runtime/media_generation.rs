//! A model call that makes media from text, `narrator.speak(text)` (AI
//! breadth B2) or `painter.draw(prompt)` (B3): one path for tracing,
//! replay and holding the answer to the declared format, so every kind of
//! generated media is recorded and replayed alike.
//!
//! The call is a `model_call` named for the model and method, with the
//! model's identity and the text; then one `model_result` holding the media,
//! its media type and its SHA-256. A replay gives back the recorded media
//! without calling the provider; other text, or another model, diverges.

use corvid_trace_schema::TraceEvent;

use super::paid_calls::PaidCall;
use super::Runtime;
use crate::errors::RuntimeError;
use crate::replay::ReplayedModelCall;
use crate::tracing::now_ms;

/// One call that makes media.
pub(super) struct MediaCall {
    /// `narrator.speak`: the model and method.
    pub label: String,
    /// What the trace calls the model's format: `speech` or `image`.
    pub kind: &'static str,
    /// The kind of call it is in a durable job's journal.
    pub paid: PaidCall,
    /// The model's identity, which a replay must match.
    pub identity: String,
    pub inputs: Vec<serde_json::Value>,
    /// `openai:gpt-image-1`: the provider and its id for the model.
    pub backend: String,
    /// The declared format, and the field that declared it (`speaks`).
    pub format: corvid_ast::MediaFormat,
    pub declared_by: &'static str,
    /// Reads what a file is from its bytes, and what the media is called
    /// in a message: `audio`, `an image`.
    pub recognise: fn(&[u8]) -> Option<&'static str>,
    pub noun: &'static str,
}

impl MediaCall {
    pub(super) fn failed(&self, message: String) -> RuntimeError {
        RuntimeError::AdapterFailed { adapter: self.label.clone(), message }
    }

    /// The provider's answer, held to the declared format: `speaks: mp3`
    /// always gives MP3.
    fn held_to_format(&self, media: Vec<u8>) -> Result<Vec<u8>, RuntimeError> {
        match (self.recognise)(&media) {
            Some(found) if found == self.format.media_type => Ok(media),
            found => Err(self.failed(format!(
                "the provider answered {}, and the model declares `{}: {}`",
                found.map_or(format!("something that is not {}", self.noun), |found| format!("`{found}`")),
                self.declared_by,
                self.format.name
            ))),
        }
    }

    /// The media a trace, or a durable job's journal, recorded.
    fn recorded_media(&self, recorded: Vec<serde_json::Value>) -> Result<Vec<u8>, RuntimeError> {
        let [answer] = recorded.as_slice() else {
            return Err(self.failed(format!("the recorded call has {} answers, not one", recorded.len())));
        };
        let text = answer.get("media").and_then(serde_json::Value::as_str).ok_or_else(|| self.failed("the recorded answer holds no media".to_string()))?;
        Ok(corvid_crypto::Bytes::from_base64(text).map_err(|message| self.failed(message))?.as_slice().to_vec())
    }

    /// The trace's record of the media: the bytes, which a replay gives
    /// back, with the media type and SHA-256 so a reader can tell answers
    /// apart without decoding them.
    fn record(&self, media: &[u8]) -> serde_json::Value {
        let bytes = corvid_crypto::Bytes::new(media);
        serde_json::json!({
            "media": bytes.to_base64(),
            "media_type": self.format.media_type,
            "sha256": corvid_crypto::sha256(&bytes).to_hex(),
        })
    }
}

impl Runtime {
    /// Make `call`'s media, asking the provider through `live` unless a
    /// replay serves the recorded media. See the module docs.
    pub(super) async fn generate_media<F, Fut>(&self, call: MediaCall, live: F) -> Result<Vec<u8>, RuntimeError>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, RuntimeError>>,
    {
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: call.label.clone(),
                format: call.kind.to_string(),
                sha256: call.identity.clone(),
                inputs: call.inputs.clone(),
                backend: Some(call.backend.clone()),
            });
        }
        let started = std::time::Instant::now();
        let media = match self.replay_source()? {
            // In a durable job, media an earlier attempt was given is
            // served from the job's journal, and the provider is not asked.
            None => {
                let held = || async { call.held_to_format(live().await?) };
                let recorded_as = |media: &Vec<u8>| Some(vec![call.record(media)]);
                self.paid_once(call.paid, &call.label, &call.identity, &call.inputs, recorded_as, |recorded| call.recorded_media(recorded), held).await?
            }
            Some(replay) => match replay.replay_model_call(&call.label, &call.identity, &call.inputs)? {
                ReplayedModelCall::Served(recorded) => call.recorded_media(recorded)?,
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let fresh = call.held_to_format(live().await?)?;
                    replay.compare_model_outputs(step, &call.label, recorded, vec![call.record(&fresh)]);
                    fresh
                }
            },
        };
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: call.label.clone(),
                outputs: vec![call.record(&media)],
                latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                unusable: None,
            });
        }
        Ok(media)
    }
}
