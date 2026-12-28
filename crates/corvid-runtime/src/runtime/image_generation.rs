//! `painter.draw(prompt)` on a declared model that `draws:` a format (AI
//! breadth B3): the prompt goes to the model's provider, and the image comes
//! back as `Bytes` in the declared format, size and quality.
//!
//! It is traced, replayed and held to its format as all generated media is
//! (see `media_generation`), named `painter.draw`, with the prompt, and an
//! identity that hashes the size and format with the model, since each
//! changes what is drawn.

use std::sync::Arc;

use futures::future::BoxFuture;

use super::media_generation::MediaCall;
use super::Runtime;
use crate::errors::RuntimeError;

/// The provider that draws an image from a prompt.
pub trait Painter: Send + Sync {
    fn draw<'a>(&'a self, prompt: &'a str, size: &'a str, quality: &'a str, format: corvid_ast::MediaFormat) -> BoxFuture<'a, Result<Vec<u8>, String>>;
}

/// A declared image model: its provider, the provider's id for it, the
/// size and format it draws in, and the painter that calls it.
pub struct ImageModel {
    pub provider: String,
    pub model_id: String,
    pub size: String,
    /// The provider's quality setting, which sets the price of a drawing.
    pub quality: String,
    pub format: corvid_ast::MediaFormat,
    /// `None` when the provider's key is unset, or Corvid does not yet draw
    /// with that provider; a call then fails by name.
    pub painter: Option<Arc<dyn Painter>>,
}

impl ImageModel {
    fn identity(&self) -> String {
        crate::embedding_column::model_identity(&self.provider, &format!("{}|size={}|quality={}|format={}", self.model_id, self.size, self.quality, self.format.name))
    }
}

impl Runtime {
    /// Make the model the program declares as `name` an image model its
    /// `draw` calls reach. A painter already set for the name, as a test
    /// sets one, is kept. A format the checker did not accept is never
    /// registered.
    pub fn register_image_model(&self, name: &str, provider: &str, model_id: &str, format: &str, size: &str, quality: &str) {
        let Some(format) = corvid_ast::image_format(format) else { return };
        let mut models = self.image_models.write().unwrap();
        if models.get(name).is_some_and(|model| model.painter.is_some()) {
            return;
        }
        let painter = match provider {
            "openai" => crate::llm::providers::provider_named("openai")
                .and_then(|provider| provider.key_from_env())
                .map(|key| Arc::new(OpenAiPainter::new(key, model_id).trusting(&self.http_trust)) as Arc<dyn Painter>),
            _ => None,
        };
        models.insert(
            name.to_string(),
            Arc::new(ImageModel {
                provider: provider.to_string(),
                model_id: model_id.to_string(),
                size: size.to_string(),
                quality: quality.to_string(),
                format,
                painter,
            }),
        );
    }

    /// Answer the image model `name` with `painter`, as a test does against
    /// a fake server.
    pub fn set_painter(&self, name: &str, provider: &str, model_id: &str, format: &str, size: &str, quality: &str, painter: Arc<dyn Painter>) {
        let Some(format) = corvid_ast::image_format(format) else { return };
        self.image_models.write().unwrap().insert(
            name.to_string(),
            Arc::new(ImageModel {
                provider: provider.to_string(),
                model_id: model_id.to_string(),
                size: size.to_string(),
                quality: quality.to_string(),
                format,
                painter: Some(painter),
            }),
        );
    }

    /// Draw `prompt` with the declared model `name`. See the module docs.
    pub async fn draw(&self, name: &str, prompt: &str) -> Result<Vec<u8>, RuntimeError> {
        let label = format!("{name}.draw");
        let model = self.image_models.read().unwrap().get(name).cloned().ok_or_else(|| RuntimeError::AdapterFailed {
            adapter: label.clone(),
            message: format!("the model `{name}` was not registered as an image model"),
        })?;
        let call = MediaCall {
            label,
            kind: "image",
            paid: super::paid_calls::PaidCall::Image,
            identity: model.identity(),
            inputs: vec![serde_json::json!({ "prompt": prompt })],
            backend: format!("{}:{}", model.provider, model.model_id),
            format: model.format,
            declared_by: "draws",
            recognise: super::media_kind::image_media_type,
            noun: "an image",
        };
        let live = || async {
            let painter = model.painter.as_ref().ok_or_else(|| missing_painter(name, &model))?;
            painter
                .draw(prompt, &model.size, &model.quality, model.format)
                .await
                .map_err(|message| RuntimeError::AdapterFailed { adapter: format!("{name}.draw"), message })
        };
        self.generate_media(call, live).await
    }
}

/// Why an image model cannot be called: its provider's key is unset, or
/// Corvid does not yet draw with that provider.
fn missing_painter(name: &str, model: &ImageModel) -> RuntimeError {
    match crate::llm::providers::provider_named(&model.provider) {
        Some(provider) if model.provider == "openai" => RuntimeError::ModelKeyMissing {
            model: name.to_string(),
            provider: provider.name.to_string(),
            key_vars: provider.key_vars.iter().map(|var| var.to_string()).collect(),
        },
        _ => RuntimeError::AdapterFailed {
            adapter: format!("{name}.draw"),
            message: format!("Corvid draws with OpenAI models for now, not `{}`", model.provider),
        },
    }
}

/// OpenAI's image endpoint, asked for one image in the declared size and
/// format.
pub struct OpenAiPainter {
    api_key: String,
    model: String,
    base_url: String,
    client: reqwest::Client,
}

impl OpenAiPainter {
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

/// The client an image provider is called with: drawing can take minutes.
fn provider_client(trust: &crate::http_trust::HttpTrust) -> reqwest::Client {
    trust.client_builder().timeout(std::time::Duration::from_secs(300)).build().expect("reqwest client builds with default config")
}

impl Painter for OpenAiPainter {
    fn draw<'a>(&'a self, prompt: &'a str, size: &'a str, quality: &'a str, format: corvid_ast::MediaFormat) -> BoxFuture<'a, Result<Vec<u8>, String>> {
        Box::pin(async move {
            let url = format!("{}/v1/images/generations", self.base_url.trim_end_matches('/'));
            let response = self
                .client
                .post(&url)
                .header("Authorization", format!("Bearer {}", self.api_key))
                .json(&serde_json::json!({ "model": self.model, "prompt": prompt, "size": size, "quality": quality, "n": 1, "output_format": format.name }))
                .send()
                .await
                .map_err(|error| crate::http_trust::refused_or(error, "POST", |error| format!("the request to the provider failed: {error}")))?;
            let status = response.status();
            let body = response.text().await.map_err(|error| format!("reading the provider's answer failed: {}", crate::library_error::message(&error)))?;
            if !status.is_success() {
                return Err(format!("the provider answered HTTP {status}: {body}"));
            }
            image_from_answer(&body)
        })
    }
}

/// The one image in OpenAI's answer, `{"data": [{"b64_json": ...}]}`.
fn image_from_answer(body: &str) -> Result<Vec<u8>, String> {
    let answer: serde_json::Value = serde_json::from_str(body).map_err(|error| format!("the provider's answer is not JSON: {error}"))?;
    let images = answer.get("data").and_then(serde_json::Value::as_array).ok_or("the provider's answer holds no images")?;
    let [image] = images.as_slice() else {
        return Err(format!("the provider answered {} images for one prompt", images.len()));
    };
    let encoded = image
        .get("b64_json")
        .and_then(serde_json::Value::as_str)
        .ok_or("the provider answered a link instead of the image; Corvid reads the image itself, so use a model that returns it, such as `gpt-image-1`")?;
    corvid_crypto::Bytes::from_base64(encoded).map(|bytes| bytes.as_slice().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_image_is_read_and_a_link_or_several_are_refused() {
        let png = corvid_crypto::Bytes::new(b"\x89PNG\r\n\x1a\n").to_base64();
        assert_eq!(image_from_answer(&format!(r#"{{"data":[{{"b64_json":"{png}"}}]}}"#)).unwrap(), b"\x89PNG\r\n\x1a\n");
        assert!(image_from_answer(r#"{"data":[{"url":"https://example.com/a.png"}]}"#).unwrap_err().contains("a link instead of the image"));
        assert!(image_from_answer(&format!(r#"{{"data":[{{"b64_json":"{png}"}},{{"b64_json":"{png}"}}]}}"#)).unwrap_err().contains("2 images"));
    }
}
