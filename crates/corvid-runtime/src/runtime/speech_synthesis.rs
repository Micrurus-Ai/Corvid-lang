//! `narrator.speak(text)` on a declared model that `speaks:` a format
//! (AI breadth B2): the text goes to the model's provider, and the speech
//! comes back as `Bytes` in the declared format and voice.
//!
//! The call is recorded as a `model_call` named `narrator.speak` with the
//! model's identity (its provider, id, voice and format hashed, since each
//! changes what is heard) and the text, as a prompt's text is recorded; then
//! one `model_result` holding the audio, its media type and its SHA-256. A
//! replay serves the recorded audio without calling the provider; other text,
//! or another model or voice, diverges.
//!
//! The provider's answer is checked against the declared format before the
//! program sees it, so `speaks: mp3` always gives MP3.

use std::sync::Arc;

use corvid_trace_schema::TraceEvent;
use futures::future::BoxFuture;

use super::Runtime;
use crate::errors::RuntimeError;
use crate::replay::ReplayedModelCall;
use crate::tracing::now_ms;

/// The provider that turns text into speech.
pub trait Speaker: Send + Sync {
    fn speak<'a>(&'a self, text: &'a str, voice: &'a str, format: corvid_ast::SpeechFormat) -> BoxFuture<'a, Result<Vec<u8>, String>>;
}

/// A declared speech model: its provider, the provider's id for it, its
/// voice and format, and the speaker that calls it.
pub struct SpeechModel {
    pub provider: String,
    pub model_id: String,
    pub voice: String,
    pub format: corvid_ast::SpeechFormat,
    /// `None` when the provider's key is unset, or Corvid does not yet
    /// speak with that provider; a call then fails by name.
    pub speaker: Option<Arc<dyn Speaker>>,
}

impl SpeechModel {
    /// What a replay must match: a changed voice or format is heard
    /// differently, so it diverges as a changed model does.
    fn identity(&self) -> String {
        crate::embedding_column::model_identity(&self.provider, &format!("{}|voice={}|format={}", self.model_id, self.voice, self.format.name))
    }
}

impl Runtime {
    /// Make the model the program declares as `name` a speech model its
    /// `speak` calls reach. A speaker already set for the name, as a test
    /// sets one, is kept. A format the checker did not accept is never
    /// registered.
    pub fn register_speech_model(&self, name: &str, provider: &str, model_id: &str, format: &str, voice: &str) {
        let Some(format) = corvid_ast::speech_format(format) else { return };
        let mut models = self.speech_models.write().unwrap();
        if models.get(name).is_some_and(|model| model.speaker.is_some()) {
            return;
        }
        let speaker = match provider {
            "openai" => crate::llm::providers::provider_named("openai")
                .and_then(|provider| provider.key_from_env())
                .map(|key| Arc::new(OpenAiSpeaker::new(key, model_id)) as Arc<dyn Speaker>),
            _ => None,
        };
        models.insert(
            name.to_string(),
            Arc::new(SpeechModel { provider: provider.to_string(), model_id: model_id.to_string(), voice: voice.to_string(), format, speaker }),
        );
    }

    /// Answer the speech model `name` with `speaker`, as a test does
    /// against a fake server.
    pub fn set_speaker(&self, name: &str, provider: &str, model_id: &str, format: &str, voice: &str, speaker: Arc<dyn Speaker>) {
        let Some(format) = corvid_ast::speech_format(format) else { return };
        self.speech_models.write().unwrap().insert(
            name.to_string(),
            Arc::new(SpeechModel {
                provider: provider.to_string(),
                model_id: model_id.to_string(),
                voice: voice.to_string(),
                format,
                speaker: Some(speaker),
            }),
        );
    }

    /// Speak `text` with the declared model `name`. See the module docs.
    pub async fn speak(&self, name: &str, text: &str) -> Result<Vec<u8>, RuntimeError> {
        let label = format!("{name}.speak");
        let failed = |message: String| RuntimeError::AdapterFailed { adapter: label.clone(), message };
        let model = self
            .speech_models
            .read()
            .unwrap()
            .get(name)
            .cloned()
            .ok_or_else(|| failed(format!("the model `{name}` was not registered as a speech model")))?;
        let identity = model.identity();
        let inputs = vec![serde_json::json!({ "text": text })];
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                format: "speech".to_string(),
                sha256: identity.clone(),
                inputs: inputs.clone(),
                backend: Some(format!("{}:{}", model.provider, model.model_id)),
            });
        }
        let started = std::time::Instant::now();
        let live = || async {
            let speaker = model.speaker.as_ref().ok_or_else(|| missing_speaker(name, &model))?;
            let audio = speaker.speak(text, &model.voice, model.format).await.map_err(failed)?;
            // Held to the declared format: `speaks: mp3` always gives MP3.
            match super::transcription_calls::audio_media_type(&audio) {
                Some(media) if media == model.format.media_type => Ok(audio),
                found => Err(failed(format!(
                    "the provider answered {}, and the model declares `speaks: {}`",
                    found.map_or("something that is not audio".to_string(), |media| format!("`{media}` audio")),
                    model.format.name
                ))),
            }
        };
        let audio = match self.replay_source()? {
            None => live().await?,
            Some(replay) => match replay.replay_model_call(&label, &identity, &inputs)? {
                ReplayedModelCall::Served(recorded) => {
                    let [answer] = recorded.as_slice() else {
                        return Err(failed(format!("the recorded call has {} answers, not one", recorded.len())));
                    };
                    let text = answer.get("audio").and_then(serde_json::Value::as_str).ok_or_else(|| failed("the recorded answer holds no audio".to_string()))?;
                    corvid_crypto::Bytes::from_base64(text).map_err(failed)?.as_slice().to_vec()
                }
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let fresh = live().await?;
                    replay.compare_model_outputs(step, &label, recorded, vec![record(&fresh, model.format)]);
                    fresh
                }
            },
        };
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label,
                outputs: vec![record(&audio, model.format)],
                latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            });
        }
        Ok(audio)
    }
}

/// The trace's record of the speech: the audio, which a replay gives back,
/// with its media type and SHA-256 so a reader can tell answers apart
/// without decoding them.
fn record(audio: &[u8], format: corvid_ast::SpeechFormat) -> serde_json::Value {
    let bytes = corvid_crypto::Bytes::new(audio);
    serde_json::json!({
        "audio": bytes.to_base64(),
        "media_type": format.media_type,
        "sha256": corvid_crypto::sha256(&bytes).to_hex(),
    })
}

/// Why a speech model cannot be called: its provider's key is unset, or
/// Corvid does not yet speak with that provider.
fn missing_speaker(name: &str, model: &SpeechModel) -> RuntimeError {
    match crate::llm::providers::provider_named(&model.provider) {
        Some(provider) if model.provider == "openai" => RuntimeError::ModelKeyMissing {
            model: name.to_string(),
            provider: provider.name.to_string(),
            key_vars: provider.key_vars.iter().map(|var| var.to_string()).collect(),
        },
        _ => RuntimeError::AdapterFailed {
            adapter: format!("{name}.speak"),
            message: format!("Corvid speaks with OpenAI models for now, not `{}`", model.provider),
        },
    }
}

/// OpenAI's speech endpoint.
pub struct OpenAiSpeaker {
    api_key: String,
    model: String,
    base_url: String,
    client: reqwest::Client,
}

impl OpenAiSpeaker {
    pub fn new(api_key: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: model.into(),
            base_url: crate::rag::OPENAI_EMBEDDING_BASE.to_string(),
            client: reqwest::Client::builder().timeout(std::time::Duration::from_secs(300)).build().unwrap_or_default(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }
}

impl Speaker for OpenAiSpeaker {
    fn speak<'a>(&'a self, text: &'a str, voice: &'a str, format: corvid_ast::SpeechFormat) -> BoxFuture<'a, Result<Vec<u8>, String>> {
        Box::pin(async move {
            let url = format!("{}/v1/audio/speech", self.base_url.trim_end_matches('/'));
            let response = self
                .client
                .post(&url)
                .header("Authorization", format!("Bearer {}", self.api_key))
                .json(&serde_json::json!({ "model": self.model, "voice": voice, "input": text, "response_format": format.name }))
                .send()
                .await
                .map_err(|error| format!("the request to the provider failed: {error}"))?;
            let status = response.status();
            let body = response.bytes().await.map_err(|error| format!("reading the provider's answer failed: {error}"))?;
            if !status.is_success() {
                return Err(format!("the provider answered HTTP {status}: {}", String::from_utf8_lossy(&body)));
            }
            Ok(body.to_vec())
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_speech_format_is_audio_the_contract_accepts_and_is_recognised() {
        let accepted = corvid_abi::app_contract::default_mime_for_format("Audio");
        for format in corvid_ast::SPEECH_FORMATS {
            assert!(accepted.iter().any(|media| media == format.media_type), "{format:?}");
        }
        assert_eq!(super::super::transcription_calls::audio_media_type(b"fLaC\0"), corvid_ast::speech_format("flac").map(|f| f.media_type));
    }
}
