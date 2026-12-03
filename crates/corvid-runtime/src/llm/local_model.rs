//! A GGUF language model the program imports (Native model inference N3),
//! as a model prompts route to: `route: _ -> local_chat`, or
//! `CORVID_MODEL=local_chat`. A typed prompt's answer is generated held to
//! its reply schema (Generation constrained to declared types). It answers by the name the program imports it as, after the test stand-in
//! and recorded answers and before every provider, so traces, replay,
//! recorded answers and evaluations treat it as any other model.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmChunkStream, LlmRequestRef, LlmResponse, LlmStreamChunk};
use corvid_models::GgufFile;
use futures::future::BoxFuture;
use std::sync::Arc;

pub struct LocalLanguageModel {
    name: String,
    file: Arc<GgufFile>,
    /// The module that imports it, `None` for the program's own file; it
    /// answers only that module's prompts.
    imported_by: Option<std::path::PathBuf>,
}

impl LocalLanguageModel {
    pub fn new(name: impl Into<String>, file: Arc<GgufFile>, imported_by: Option<std::path::PathBuf>) -> Self {
        LocalLanguageModel { name: name.into(), file, imported_by }
    }
}

impl LlmAdapter for LocalLanguageModel {
    fn name(&self) -> &str {
        &self.name
    }

    fn handles(&self, model: &str) -> bool {
        model == self.name
    }

    fn imported_by(&self) -> Option<Option<&std::path::Path>> {
        Some(self.imported_by.as_deref())
    }

    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let failed = |message: String| RuntimeError::LocalModelFailed { model: self.name.clone(), message };
            let (file, conversation, settings, schema) = self.request(req)?;
            let generated = tokio::task::spawn_blocking(move || {
                let messages: Vec<(&str, &str)> =
                    conversation.iter().map(|(role, content)| (role.as_str(), content.as_str())).collect();
                generate(&file, &messages, settings, schema.as_ref(), &mut |_| {})
            })
            .await
            .map_err(|error| failed(format!("the model's run was interrupted: {error}")))?
            .map_err(failed)?;
            Ok(generated)
        })
    }

    /// The answer's text as it is generated, typed or not (typed prompt
    /// streams TS-2b): a typed prompt's text is the value being written
    /// under its constraint, so a stream of items can yield each as it
    /// closes. The last chunk carries the usage.
    fn stream<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmChunkStream, RuntimeError>> {
        Box::pin(async move {
            let (file, conversation, settings, schema) = self.request(req)?;
            let name = self.name.clone();
            let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<Result<LlmStreamChunk, RuntimeError>>();
            tokio::task::spawn_blocking(move || {
                let messages: Vec<(&str, &str)> =
                    conversation.iter().map(|(role, content)| (role.as_str(), content.as_str())).collect();
                let piece = |delta: &str| LlmStreamChunk { delta: delta.to_string(), done: false, usage: None, confidence: None };
                let finished = generate(&file, &messages, settings, schema.as_ref(), &mut |delta| {
                    let _ = sender.send(Ok(piece(delta)));
                });
                let last = match finished {
                    Ok(generated) => Ok(LlmStreamChunk { delta: String::new(), done: true, usage: Some(generated.usage), confidence: None }),
                    Err(message) => Err(RuntimeError::LocalModelFailed { model: name, message }),
                };
                let _ = sender.send(last);
            });
            let chunks = futures::stream::unfold(receiver, |mut receiver| async move {
                receiver.recv().await.map(|chunk| (chunk, receiver))
            });
            Ok(Box::pin(chunks) as LlmChunkStream)
        })
    }
}

/// What one answer needs, owned, to run off the async thread.
type Request = (Arc<GgufFile>, Vec<(String, String)>, Settings, Option<serde_json::Value>);

impl LocalLanguageModel {
    fn request(&self, req: &LlmRequestRef<'_>) -> Result<Request, RuntimeError> {
        if req.messages.iter().any(|message| !message.images.is_empty()) {
            return Err(RuntimeError::LocalModelFailed {
                model: self.name.clone(),
                message: "a local language model reads text only, and the conversation holds an image".to_string(),
            });
        }
        let mut conversation: Vec<(String, String)> =
            req.messages.iter().map(|message| (message.role.clone(), message.content.clone())).collect();
        let schema = req.output_schema.cloned();
        conversation.push(("user".to_string(), asked(req.rendered, schema.as_ref())));
        Ok((self.file.clone(), conversation, settings(req), schema))
    }
}

#[cfg(feature = "local-models")]
type Settings = corvid_models::GenerationSettings;
#[cfg(not(feature = "local-models"))]
type Settings = ();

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
    on_text: &mut dyn FnMut(&str),
) -> Result<LlmResponse, String> {
    let text = file.conversation_text(messages).map_err(|error| error.to_string())?;
    let constraint = schema.map(corvid_models::OutputConstraint::new).transpose()?;
    let generated = file.generate_streaming(&text, settings, constraint.as_ref(), on_text).map_err(|error| error.to_string())?;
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
    _on_text: &mut dyn FnMut(&str),
) -> Result<LlmResponse, String> {
    Err("this corvid was built without local models; install a release, or build with `--features local-models`".to_string())
}
