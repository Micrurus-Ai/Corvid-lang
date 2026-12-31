//! What the runtime counts for the images a prompt sends: each model's
//! ceiling (`corvid_ast::image_token_ceiling`), read for a model by the
//! name a program calls it, and the check, after a call, that the provider
//! never counted more than the ceilings allow.
//!
//! Proposal: `docs/proposals/a-prompts-images-count-in-its-cost-estimate.md`.

use corvid_trace_schema::TraceEvent;

use crate::llm::{LlmRequestRef, TokenUsage};
use crate::tracing::now_ms;

use super::Runtime;

/// The trace event that records a provider counting more for a request
/// than its text's bytes and its images' ceilings allow.
pub const IMAGE_CEILING_PASSED_EVENT: &str = "corvid.image_ceiling_passed";

impl Runtime {
    /// The most tokens `model`, as the program names it, counts for one
    /// image: its declaration's or its catalog entry's ceiling, or, for a
    /// model named as its provider knows it, the ceiling of that name.
    /// `None` when its provider publishes none.
    pub fn image_token_ceiling(&self, model: &str) -> Option<u64> {
        let model = self.answering_model(model);
        match self.routing_catalog().get(model) {
            Some(entry) => entry.image_token_ceiling,
            None => corvid_ast::image_token_ceiling(None, model),
        }
    }

    /// What one image is charged at on `model` when its provider reports no
    /// count, as the estimate before the call counts it.
    fn image_tokens_charged(&self, model: &str) -> u64 {
        match self.routing_catalog().get(self.answering_model(model)) {
            Some(entry) => entry.image_tokens_counted(),
            None => self.image_token_ceiling(model).unwrap_or(0),
        }
    }

    /// The images a request sends, across its messages.
    pub(super) fn images_in(req: &LlmRequestRef<'_>) -> u64 {
        req.messages.iter().map(|message| message.images.len() as u64).sum()
    }

    /// The text bytes a request sends: its rendered prompt, or its messages'
    /// text when it is a conversation, and the functions it offers with
    /// what they have answered so far. A tokenizer makes at most one token
    /// per byte, so these bound the text's tokens.
    fn text_bytes(req: &LlmRequestRef<'_>) -> u64 {
        let messages: u64 = req.messages.iter().map(|message| message.content.len() as u64).sum();
        let functions: u64 =
            req.tool_turn.iter().flat_map(|turn| turn.definitions.iter().chain(&turn.history)).map(|part| part.to_string().len() as u64).sum();
        messages.max(req.rendered.len() as u64).saturating_add(functions)
    }

    /// The prompt bytes a call whose provider reported no prompt tokens is
    /// charged for: the text's bytes and each image at its model's ceiling,
    /// so a picture is never charged as nothing.
    pub(super) fn unreported_prompt_bound(&self, req: &LlmRequestRef<'_>, model: &str) -> u64 {
        let images = Self::images_in(req);
        if images == 0 {
            return req.rendered.len() as u64;
        }
        Self::text_bytes(req).saturating_add(images.saturating_mul(self.image_tokens_charged(model)))
    }

    /// After a call that sent images, the provider's own count of the
    /// prompt's tokens is held to the most the request could be: its text's
    /// bytes, its reply's schema and each image's ceiling. A count past that means the provider
    /// now counts an image for more than the ceiling Corvid holds for it,
    /// so a bound built from the ceiling could be passed: it is said on
    /// standard error and recorded in the trace, naming the model and both
    /// counts. The call is charged its real count either way.
    pub(super) fn check_image_ceiling(&self, req: &LlmRequestRef<'_>, model: &str, usage: TokenUsage) {
        let images = Self::images_in(req);
        if images == 0 || usage.prompt_tokens == 0 {
            return;
        }
        let Some(ceiling) = self.image_token_ceiling(model) else { return };
        let schema = req.output_schema.map_or(0, |schema| schema.to_string().len() as u64);
        let most = Self::text_bytes(req).saturating_add(schema).saturating_add(images.saturating_mul(ceiling));
        let reported = u64::from(usage.prompt_tokens);
        if reported <= most {
            return;
        }
        say!(
            "corvid: `{model}` counted {reported} prompt tokens for `{}`, more than its text and {images} image(s) at {ceiling} tokens each allow ({most}); \
             its image ceiling is out of date, so a cost bound counted with it could be passed. Please report it.",
            req.prompt
        );
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::HostEvent {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                name: IMAGE_CEILING_PASSED_EVENT.to_string(),
                payload: serde_json::json!({
                    "prompt": req.prompt,
                    "model": model,
                    "images": images,
                    "ceiling": ceiling,
                    "most": most,
                    "reported": reported,
                }),
            });
        }
    }
}
