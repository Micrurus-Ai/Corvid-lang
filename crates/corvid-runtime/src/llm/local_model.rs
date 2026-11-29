//! A GGUF language model the program imports (B51 N3), as a model prompts
//! route to: `route: _ -> local_chat`, or `CORVID_MODEL=local_chat`. It
//! answers by the name the program imports it as, after the test stand-in
//! and recorded answers and before every provider, so traces, replay,
//! recorded answers and evaluations treat it as any other model.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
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
            // Narrowed by refusing, as the checker does: a typed answer
            // needs generation constrained to the declared type.
            if req.output_schema.is_some() {
                return Err(failed(
                    "a local language model answers `String` prompts for now; typed answers come with generation constrained to declared types".to_string(),
                ));
            }
            if req.messages.iter().any(|message| !message.images.is_empty()) {
                return Err(failed("a local language model reads text only, and the conversation holds an image".to_string()));
            }
            let file = self.file.clone();
            let mut conversation: Vec<(String, String)> =
                req.messages.iter().map(|message| (message.role.clone(), message.content.clone())).collect();
            conversation.push(("user".to_string(), req.rendered.to_string()));
            let settings = settings(req);
            let generated = tokio::task::spawn_blocking(move || {
                let messages: Vec<(&str, &str)> =
                    conversation.iter().map(|(role, content)| (role.as_str(), content.as_str())).collect();
                generate(&file, &messages, settings)
            })
            .await
            .map_err(|error| failed(format!("the model's run was interrupted: {error}")))?
            .map_err(failed)?;
            Ok(LlmResponse::new(serde_json::Value::String(generated.0), generated.1))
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

#[cfg(feature = "local-models")]
fn generate(
    file: &GgufFile,
    messages: &[(&str, &str)],
    settings: corvid_models::GenerationSettings,
) -> Result<(String, TokenUsage), String> {
    let text = file.conversation_text(messages).map_err(|error| error.to_string())?;
    let generated = file.generate(&text, settings).map_err(|error| error.to_string())?;
    let count = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
    let usage = TokenUsage {
        prompt_tokens: count(generated.prompt_tokens),
        completion_tokens: count(generated.answer_tokens),
        total_tokens: count(generated.prompt_tokens.saturating_add(generated.answer_tokens)),
    };
    Ok((generated.text, usage))
}

// A corvid without local models cannot open a GGUF file, so it never
// registers one; these keep the type whole without the backend.
#[cfg(not(feature = "local-models"))]
fn settings(_req: &LlmRequestRef<'_>) {}

#[cfg(not(feature = "local-models"))]
fn generate(_file: &GgufFile, _messages: &[(&str, &str)], _settings: ()) -> Result<(String, TokenUsage), String> {
    Err("this corvid was built without local models; install a release, or build with `--features local-models`".to_string())
}
