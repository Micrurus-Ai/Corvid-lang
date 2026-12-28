//! OpenAI-compatible adapter — the universal escape hatch for any
//! inference server that exposes `/v1/chat/completions`.
//!
//! Covers (non-exhaustive): OpenRouter, Together AI, Anyscale, Groq,
//! Fireworks, DeepInfra, Mistral's hosted API, Azure OpenAI, llama.cpp
//! server, vLLM, LM Studio, OpenAI itself when accessed via a
//! non-default base URL. One adapter, dozens of backends.
//!
//! Model spec convention in `CORVID_MODEL`:
//!   `openai-compat:<base-url>:<model>`
//!
//! Examples:
//!   `openai-compat:https://api.together.xyz/v1:meta-llama/Llama-3.3-70B-Instruct-Turbo`
//!   `openai-compat:http://localhost:8080/v1:my-local-model`
//!   `openai-compat:https://openrouter.ai/api/v1:anthropic/claude-3.5-sonnet`
//!
//! Auth: API key from `OPENAI_COMPAT_API_KEY` env var. Empty key sends
//! no Authorization header (works for local servers without auth).
//!
//! Why a separate adapter from `openai.rs`: vanilla OpenAI keys off
//! `gpt-*` / `o*-*` model prefixes (no URL needed); compat keys off the
//! `openai-compat:` namespace (URL required per call). Conflating the
//! two would force one of: per-call URL parsing on every gpt-* request
//! (waste), or a magic `openai-compat:` prefix on top of `gpt-*`
//! (confusing). Two adapters with clean handles() splits is the right
//! architectural shape.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::time::Duration;

pub const OPENAI_COMPAT_MODEL_PREFIX: &str = "openai-compat:";

pub struct OpenAiCompatibleAdapter {
    api_key: String,
    client: reqwest::Client,
}

impl OpenAiCompatibleAdapter {
    /// Build with an API key (may be empty for local servers without auth).
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), client: build_client(&crate::http_trust::HttpTrust::built_in_only()) }
    }

    /// Trust the certificate authorities `trust` names besides the
    /// built-in roots: a company's own model gateway signed by its own
    /// authority.
    pub fn trusting(mut self, trust: &crate::http_trust::HttpTrust) -> Self {
        self.client = build_client(trust);
        self
    }
}

fn build_client(trust: &crate::http_trust::HttpTrust) -> reqwest::Client {
    trust
        .client_builder()
        // Long timeout for local servers running on CPU.
        .timeout(Duration::from_secs(180))
        .build()
        .expect("reqwest client builds with default config")
}

/// Whether an OpenAI-compatible server serves `model` (`openai-compat:...`).
pub fn handles_model(model: &str) -> bool {
    model.starts_with(OPENAI_COMPAT_MODEL_PREFIX)
}

impl LlmAdapter for OpenAiCompatibleAdapter {
    fn name(&self) -> &str {
        "openai-compat"
    }

    fn supports_tool_turns(&self) -> bool { true }

    fn trusting(&self, trust: &crate::http_trust::HttpTrust) -> Option<std::sync::Arc<dyn LlmAdapter>> {
        Some(std::sync::Arc::new(OpenAiCompatibleAdapter { api_key: self.api_key.clone(), client: build_client(trust) }))
    }

    fn handles(&self, model: &str) -> bool {
        handles_model(model)
    }

    fn stream<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<crate::llm::LlmChunkStream, RuntimeError>> {
        Box::pin(async move {
            let (base, model) = parse_spec(req.model)?;
            let mut request = self.client.post(format!("{}/chat/completions", base.trim_end_matches('/')));
            if !self.api_key.is_empty() { request = request.bearer_auth(&self.api_key); }
            super::openai::stream_chat(self, req, request, model, "openai-compat").await
        })
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let (base_url, model_name) = parse_spec(&req.model)?;
            crate::known_secrets::note_address(base_url);
            let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));

            let mut body = super::openai::build_request_body(req);
            body["model"] = json!(model_name);

            let mut request = self
                .client
                .post(&url)
                .header("content-type", "application/json")
                .json(&super::written_order::NameBeforeContents(&body));
            if !self.api_key.is_empty() {
                request = request
                    .header("Authorization", format!("Bearer {}", self.api_key));
            }

            let resp = request
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "openai-compat".into(),
                    message: crate::http_trust::refused_or(e, "POST", |e| {
                        format!("HTTP send failed (server `{}`): {e}", crate::http_redact::printable_address(base_url))
                    }),
                })?;

            let status = resp.status();
            let body_text = resp.text().await.map_err(|e| RuntimeError::AdapterFailed {
                adapter: "openai-compat".into(),
                message: format!("reading response body failed: {}", crate::library_error::message(&e)),
            })?;
            if !status.is_success() {
                return Err(RuntimeError::AdapterFailed {
                    adapter: "openai-compat".into(),
                    message: format!("HTTP {status} from `{}`: {body_text}", crate::http_redact::printable_address(base_url)),
                });
            }

            let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
                RuntimeError::AdapterFailed {
                    adapter: "openai-compat".into(),
                    message: format!(
                        "response body is not JSON: {e} (body: {body_text})"
                    ),
                }
            })?;

            // Reuse the OpenAI extractor — same response shape by
            // definition for any compatible server.
            if req.tool_turn.is_some() {
                if let Some(message) = super::openai::tool_call_message(&parsed)? {
                    return Ok(LlmResponse::new(message, super::openai::extract_usage(&parsed)));
                }
            }
            let mut response = extract_response_compat(&parsed, req.output_schema.is_some())?;
            // The request is OpenAI's, so its schema was sent object-rooted.
            if let Some(schema) = &req.output_schema {
                response.value = super::openai_strict::answer_from_openai(schema, response.value)
                    .map_err(|message| RuntimeError::AdapterFailed { adapter: "openai-compat".into(), message })?;
            }
            Ok(response)
        })
    }
}

/// Parse `openai-compat:<base>:<model>` into `(base, model)`.
///
/// `<base>` may itself contain colons (https URLs do) so we can't
/// split-on-colon naively. Strategy: strip the `openai-compat:`
/// prefix, find the LAST `:` that separates URL from model name.
/// This works for every URL-shaped base because URLs end with a path
/// segment that doesn't contain `:` after the optional `://`. The
/// last colon in the remaining string is the URL/model separator.
fn parse_spec(model: &str) -> Result<(&str, &str), RuntimeError> {
    let rest = model
        .strip_prefix(OPENAI_COMPAT_MODEL_PREFIX)
        .ok_or_else(|| RuntimeError::AdapterFailed {
            adapter: "openai-compat".into(),
            message: format!("model `{model}` is missing the `openai-compat:` prefix"),
        })?;
    let cut = rest.rfind(':').ok_or_else(|| RuntimeError::AdapterFailed {
        adapter: "openai-compat".into(),
        message: format!(
            "model spec `{model}` is malformed — expected `openai-compat:<base-url>:<model>`"
        ),
    })?;
    let (base, model_with_colon) = rest.split_at(cut);
    let model_name = &model_with_colon[1..]; // skip the colon
    if base.is_empty() || model_name.is_empty() {
        return Err(RuntimeError::AdapterFailed {
            adapter: "openai-compat".into(),
            message: format!(
                "model spec `{model}` has empty base-url or model — expected `openai-compat:<base-url>:<model>`"
            ),
        });
    }
    Ok((base, model_name))
}

/// The text answer of a server that speaks OpenAI's API: the same shape
/// as OpenAI's own by definition, so it is read by the same function.
fn extract_response_compat(
    parsed: &Value,
    expect_structured: bool,
) -> Result<LlmResponse, RuntimeError> {
    // One reading, OpenAI's own: this was a second copy, and it would
    // have gone on refusing an answer written in parts after the first
    // learned to read one.
    super::openai::extract_response_as("openai-compat", parsed, expect_structured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_compat_prefix_only() {
        let a = OpenAiCompatibleAdapter::new("k");
        assert!(a.handles("openai-compat:http://localhost:8080/v1:my-model"));
        assert!(a.handles("openai-compat:https://api.together.xyz/v1:meta-llama/Llama-3.3-70B"));
        assert!(!a.handles("gpt-4o-mini"));
        assert!(!a.handles("claude-opus-4-6"));
        assert!(!a.handles("ollama:llama3.2"));
    }

    #[test]
    fn parse_spec_basic_url() {
        let (base, model) =
            parse_spec("openai-compat:https://api.together.xyz/v1:meta-llama/Llama-3").unwrap();
        assert_eq!(base, "https://api.together.xyz/v1");
        assert_eq!(model, "meta-llama/Llama-3");
    }

    #[test]
    fn parse_spec_local_with_port() {
        let (base, model) =
            parse_spec("openai-compat:http://localhost:8080/v1:my-model").unwrap();
        assert_eq!(base, "http://localhost:8080/v1");
        assert_eq!(model, "my-model");
    }

    #[test]
    fn parse_spec_rejects_malformed() {
        assert!(parse_spec("openai-compat:nocolon").is_err());
        assert!(parse_spec("openai-compat::model").is_err());
        assert!(parse_spec("openai-compat:url:").is_err());
    }
}
