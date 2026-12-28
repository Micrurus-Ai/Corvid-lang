//! `narrator.speak(text)` on a declared model that `speaks:` a format
//! (AI breadth B2): the text goes to the model's provider, and the speech
//! comes back as `Bytes` in the declared format and voice.
//!
//! It is traced, replayed and held to its format as all generated media is
//! (see `media_generation`), named `narrator.speak`, with the text, and an
//! identity that hashes the voice and format with the model, since each
//! changes what is heard.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::media_generation::MediaCall;
use super::Runtime;
use crate::errors::RuntimeError;

/// The provider that turns text into speech.
pub trait Speaker: Send + Sync {
    fn speak<'a>(&'a self, text: &'a str, voice: &'a str, format: corvid_ast::MediaFormat) -> BoxFuture<'a, Result<Vec<u8>, String>>;
}

/// A declared speech model: its provider, the provider's id for it, its
/// voice and format, and the speaker that calls it.
pub struct SpeechModel {
    pub provider: String,
    pub model_id: String,
    pub voice: String,
    pub format: corvid_ast::MediaFormat,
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
                .map(|key| Arc::new(OpenAiSpeaker::new(key, model_id).trusting(&self.http_trust)) as Arc<dyn Speaker>),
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
        let model = self.speech_models.read().unwrap().get(name).cloned().ok_or_else(|| RuntimeError::AdapterFailed {
            adapter: label.clone(),
            message: format!("the model `{name}` was not registered as a speech model"),
        })?;
        let call = MediaCall {
            label,
            kind: "speech",
            paid: super::paid_calls::PaidCall::Speech,
            identity: model.identity(),
            inputs: vec![serde_json::json!({ "text": text })],
            backend: format!("{}:{}", model.provider, model.model_id),
            format: model.format,
            declared_by: "speaks",
            recognise: super::media_kind::audio_media_type,
            noun: "audio",
        };
        let live = || async {
            let speaker = model.speaker.as_ref().ok_or_else(|| missing_speaker(name, &model))?;
            speaker.speak(text, &model.voice, model.format).await.map_err(|message| RuntimeError::AdapterFailed { adapter: format!("{name}.speak"), message })
        };
        self.generate_media(call, live).await
    }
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
            client: provider_client(&crate::http_trust::HttpTrust::built_in_only()),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Trust the certificate authorities `trust` names besides the
    /// built-in roots.
    pub fn trusting(mut self, trust: &crate::http_trust::HttpTrust) -> Self {
        self.client = provider_client(trust);
        self
    }
}

/// The client a speech provider is called with.
fn provider_client(trust: &crate::http_trust::HttpTrust) -> reqwest::Client {
    trust.client_builder().timeout(std::time::Duration::from_secs(300)).build().expect("reqwest client builds with default config")
}

impl Speaker for OpenAiSpeaker {
    fn speak<'a>(&'a self, text: &'a str, voice: &'a str, format: corvid_ast::MediaFormat) -> BoxFuture<'a, Result<Vec<u8>, String>> {
        Box::pin(async move {
            let url = format!("{}/v1/audio/speech", self.base_url.trim_end_matches('/'));
            let response = self
                .client
                .post(&url)
                .header("Authorization", format!("Bearer {}", self.api_key))
                .json(&serde_json::json!({ "model": self.model, "voice": voice, "input": text, "response_format": format.name }))
                .send()
                .await
                .map_err(|error| crate::http_trust::refused_or(error, "POST", |error| format!("the request to the provider failed: {error}")))?;
            let status = response.status();
            let body = response.bytes().await.map_err(|error| format!("reading the provider's answer failed: {}", crate::library_error::message(&error)))?;
            if !status.is_success() {
                return Err(format!("the provider answered HTTP {status}: {}", String::from_utf8_lossy(&body)));
            }
            Ok(body.to_vec())
        })
    }
}
