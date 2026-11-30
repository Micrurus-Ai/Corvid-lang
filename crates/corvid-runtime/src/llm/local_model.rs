//! A GGUF language model the program imports (Native model inference N3),
//! as a model prompts route to: `route: _ -> local_chat`, or
//! `CORVID_MODEL=local_chat`. A typed prompt's answer is generated held to
//! its reply schema (Generation constrained to declared types). It answers by the name the program imports it as, after the test stand-in
//! and recorded answers and before every provider, so traces, replay,
//! recorded answers and evaluations treat it as any other model.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse};
use corvid_models::GgufFile;
use futures::future::BoxFuture;
use std::sync::Arc;

pub struct LocalLanguageModel {
    name: String,
    file: Arc<GgufFile>,
}

impl LocalLanguageModel {
    pub fn new(name: impl Into<String>, file: Arc<GgufFile>) -> Self {
        LocalLanguageModel { name: name.into(), file }
    }
}

impl LlmAdapter for LocalLanguageModel {
    fn name(&self) -> &str {
        &self.name
    }

    fn handles(&self, model: &str) -> bool {
        model == self.name
    }

    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let failed = |message: String| RuntimeError::LocalModelFailed { model: self.name.clone(), message };
            if req.messages.iter().any(|message| !message.images.is_empty()) {
                return Err(failed("a local language model reads text only, and the conversation holds an image".to_string()));
            }
            let file = self.file.clone();
            let mut conversation: Vec<(String, String)> =
                req.messages.iter().map(|message| (message.role.clone(), message.content.clone())).collect();
            let schema = req.output_schema.cloned();
            conversation.push(("user".to_string(), asked(req.rendered, schema.as_ref())));
            let settings = settings(req);
            let generated = tokio::task::spawn_blocking(move || {
                let messages: Vec<(&str, &str)> =
                    conversation.iter().map(|(role, content)| (role.as_str(), content.as_str())).collect();
                generate(&file, &messages, settings, schema.as_ref())
            })
            .await
            .map_err(|error| failed(format!("the model's run was interrupted: {error}")))?
            .map_err(failed)?;
            Ok(generated)
        })
    }
}

#[cfg(feature = "local-models")]
fn settings(req: &LlmRequestRef<'_>) -> corvid_models::GenerationSettings {
    use rand_core::RngCore;
    corvid_models::GenerationSettings {
        temperature: req.sampling.temperature,
        top_p: req.sampling.top_p,
        max_tokens: req.sampling.max_tokens,
        seed: rand_core::OsRng.next_u64(),
    }
}

/// The prompt as the model is asked it: a typed answer's prompt is
/// followed by the shape line, the same text the driver counted against
/// the model's context.
#[cfg(feature = "local-models")]
fn asked(rendered: &str, schema: Option<&serde_json::Value>) -> String {
    match schema {
        Some(schema) => format!("{rendered}{}", corvid_models::shape_instruction(schema)),
        None => rendered.to_string(),
    }
}

/// The model's answer: text, or for a typed prompt a value generated held
/// to its reply schema (Generation constrained to declared types), which
/// the prompt then decodes and checks as any model's structured answer.
#[cfg(feature = "local-models")]
fn generate(
    file: &GgufFile,
    messages: &[(&str, &str)],
    settings: corvid_models::GenerationSettings,
    schema: Option<&serde_json::Value>,
) -> Result<LlmResponse, String> {
    let text = file.conversation_text(messages).map_err(|error| error.to_string())?;
    let generated = match schema {
        Some(schema) => {
            let constraint = corvid_models::OutputConstraint::new(schema)?;
            file.generate_value(&text, settings, &constraint).map_err(|error| error.to_string())?
        }
        None => file.generate(&text, settings).map_err(|error| error.to_string())?,
    };
    let answer = match schema {
        Some(_) => serde_json::from_str(&generated.text)
            .map_err(|error| format!("the constrained answer is not JSON, which the constraint should make impossible: {error}"))?,
        None => serde_json::Value::String(generated.text.clone()),
    };
    let count = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
    let usage = crate::llm::TokenUsage {
        prompt_tokens: count(generated.prompt_tokens),
        completion_tokens: count(generated.answer_tokens),
        total_tokens: count(generated.prompt_tokens.saturating_add(generated.answer_tokens)),
        cache_read_tokens: 0,
        cache_write_tokens: 0,
    };
    let mut response = LlmResponse::new(answer, usage);
    // The trace records what generated it: two engines or devices can
    // round differently.
    response.engine = Some(file.engine().name().to_string());
    response.device = Some(generated.device.name().to_string());
    Ok(response)
}

// A corvid without local models cannot open a GGUF file, so it never
// registers one; these keep the type whole without the backend.
#[cfg(not(feature = "local-models"))]
fn settings(_req: &LlmRequestRef<'_>) {}

#[cfg(not(feature = "local-models"))]
fn asked(rendered: &str, _schema: Option<&serde_json::Value>) -> String {
    rendered.to_string()
}

#[cfg(not(feature = "local-models"))]
fn generate(
    _file: &GgufFile,
    _messages: &[(&str, &str)],
    _settings: (),
    _schema: Option<&serde_json::Value>,
) -> Result<LlmResponse, String> {
    Err("this corvid was built without local models; install a release, or build with `--features local-models`".to_string())
}
