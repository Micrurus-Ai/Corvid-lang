//! Ollama adapter — local-first LLM inference.
//!
//! Speaks `POST /api/chat` against the local Ollama server (default
//! `http://localhost:11434`). Corvid's local-first story means users
//! running Ollama get full Corvid functionality with no API key, no
//! network egress, no per-token cost. Critical for privacy-sensitive
//! deployments and offline development.
//!
//! Model spec convention: `ollama:<model-name>` in `CORVID_MODEL`. The
//! `ollama:` prefix routes to this adapter; `<model-name>` is what
//! Ollama itself sees (e.g. `llama3.2`, `qwen2.5-coder:7b`,
//! `mistral-nemo`). Override the server URL with `OLLAMA_BASE_URL` if
//! you're running a non-default Ollama instance.
//!
//! Structured output: Ollama's chat API supports `format: "json"` and
//! more recently a `format: <json-schema>` field for stricter output.
//! Corvid uses the schema field when an `output_schema` is provided
//! (matches OpenAI's structured-output behaviour); falls back to
//! plain text completion otherwise.
//!
//! Out of scope: streaming responses, multi-modal inputs, custom
//! sampling parameters.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::time::Duration;

pub const OLLAMA_DEFAULT_BASE: &str = "http://localhost:11434";
pub const OLLAMA_MODEL_PREFIX: &str = "ollama:";

/// Where Ollama is: `OLLAMA_BASE_URL`, or this computer. The one reading of
/// it, for prompts, embeddings and the search for a model to suggest.
pub(crate) fn base_url() -> String {
    std::env::var("OLLAMA_BASE_URL").ok().filter(|set| !set.trim().is_empty()).unwrap_or_else(|| OLLAMA_DEFAULT_BASE.to_string())
}

pub struct OllamaAdapter {
    base_url: String,
    client: reqwest::Client,
}

impl OllamaAdapter {
    /// Build with the default base URL (`http://localhost:11434`).
    /// Override via env: `OLLAMA_BASE_URL=http://my-ollama:11434`.
    pub fn new() -> Self {
        let base = base_url();
        crate::known_secrets::note_address(&base);
        Self { base_url: base, client: build_client(&crate::http_trust::HttpTrust::built_in_only()) }
    }

    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base_url = base.into();
        crate::known_secrets::note_address(&self.base_url);
        self
    }

    /// Trust the certificate authorities `trust` names besides the
    /// built-in roots: an Ollama served over HTTPS behind a company's own
    /// authority.
    pub fn trusting(mut self, trust: &crate::http_trust::HttpTrust) -> Self {
        self.client = build_client(trust);
        self
    }
}

fn build_client(trust: &crate::http_trust::HttpTrust) -> reqwest::Client {
    trust
        .client_builder()
        // Long timeout — local models on CPU can take 30s+ for a single
        // response on modest hardware.
        .timeout(Duration::from_secs(180))
        .build()
        .expect("reqwest client builds with default config")
}

impl Default for OllamaAdapter {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether Ollama serves `model` (`ollama:<name>`).
pub fn handles_model(model: &str) -> bool {
    model.starts_with(OLLAMA_MODEL_PREFIX)
}

impl LlmAdapter for OllamaAdapter {
    fn name(&self) -> &str {
        "ollama"
    }

    fn handles(&self, model: &str) -> bool {
        handles_model(model)
    }

    fn trusting(&self, trust: &crate::http_trust::HttpTrust) -> Option<std::sync::Arc<dyn LlmAdapter>> {
        Some(std::sync::Arc::new(OllamaAdapter { base_url: self.base_url.clone(), client: build_client(trust) }))
    }

    /// The answer as it streams (JSON lines, the last `done: true` with the
    /// counts), from the same request a whole call sends. A typed stream's
    /// items are passed on as the JSON text is written (typed prompt
    /// streams TS-3); any other structured answer is read whole.
    fn stream<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<crate::llm::LlmChunkStream, RuntimeError>> {
        use futures::StreamExt;
        Box::pin(async move {
            let items = req.output_schema.and_then(super::item_relay::item_schema).is_some();
            if req.output_schema.is_some() && !items {
                let resp = self.call(req).await?;
                let text = match resp.value {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                };
                return Ok(Box::pin(futures::stream::once(async move {
                    Ok(crate::llm::LlmStreamChunk { delta: text, done: true, usage: Some(resp.usage), confidence: None })
                })) as crate::llm::LlmChunkStream);
            }
            let url = format!("{}/api/chat", self.base_url.trim_end_matches('/'));
            let resp = self
                .client
                .post(&url)
                .header("content-type", "application/json")
                .json(&super::written_order::NameBeforeContents(&request_body(req, true)))
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "ollama".into(),
                    message: crate::http_trust::send_failure(e, "POST"),
                })?;
            let status = resp.status();
            if !status.is_success() {
                let body_text = resp.text().await.unwrap_or_default();
                return Err(RuntimeError::AdapterFailed {
                    adapter: "ollama".into(),
                    message: format!("HTTP {status}: {body_text}"),
                });
            }
            let lines = super::sse::response_lines(resp, "ollama");
            let raw: crate::llm::LlmChunkStream = Box::pin(lines.filter_map(|line| async move {
                let line = match line {
                    Ok(l) => l,
                    Err(e) => return Some(Err(e)),
                };
                let json: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
                let done = json["done"].as_bool().unwrap_or(false);
                let delta = json["message"]["content"].as_str().unwrap_or_default().to_string();
                if delta.is_empty() && !done {
                    return None;
                }
                let usage = done.then(|| extract_usage(&json));
                Some(Ok(crate::llm::LlmStreamChunk { delta, done, usage, confidence: None }))
            }));
            if items {
                return Ok(super::item_relay::relay_items(raw, Box::new(Ok), "ollama"));
            }
            Ok(raw)
        })
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let url = format!("{}/api/chat", self.base_url.trim_end_matches('/'));
            let body = request_body(req, false);

            let resp = self
                .client
                .post(&url)
                .header("content-type", "application/json")
                .json(&super::written_order::NameBeforeContents(&body))
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "ollama".into(),
                    message: crate::http_trust::refused_or(e, "POST", |e| {
                        format!("HTTP send failed (is Ollama running at {}?): {e}", crate::http_redact::printable_address(&self.base_url))
                    }),
                })?;

            let status = resp.status();
            let body_text = resp.text().await.map_err(|e| RuntimeError::AdapterFailed {
                adapter: "ollama".into(),
                message: format!("reading response body failed: {}", crate::library_error::message(&e)),
            })?;
            if !status.is_success() {
                return Err(RuntimeError::AdapterFailed {
                    adapter: "ollama".into(),
                    message: format!("HTTP {status}: {body_text}"),
                });
            }

            let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
                RuntimeError::AdapterFailed {
                    adapter: "ollama".into(),
                    message: format!("response body is not JSON: {e} (body: {body_text})"),
                }
            })?;
            extract_response(&parsed, req.output_schema.is_some())
        })
    }
}

/// The request body a call and a stream both send: the conversation, the
/// sampling options and the reply schema.
fn request_body(req: &LlmRequestRef<'_>, stream: bool) -> Value {
    let model_name = req
        .model
        .strip_prefix(OLLAMA_MODEL_PREFIX)
        .unwrap_or(&req.model);

    let mut body = json!({
        "model": model_name,
        // `stream: false` returns the whole answer in one object;
        // `stream: true`, JSON lines.
        "stream": stream,
        "messages": if req.messages.is_empty() {
            json!([{"role": "user", "content": req.rendered}])
        } else {
            serde_json::Value::Array(
                req.messages
                    .iter()
                    .map(message_json)
                    .collect(),
            )
        },
    });
    // Sampling (46a): Ollama takes these under `options`.
    {
        let mut opts = serde_json::Map::new();
        if let Some(t) = req.sampling.temperature {
            opts.insert("temperature".into(), json!(t));
        }
        if let Some(p) = req.sampling.top_p {
            opts.insert("top_p".into(), json!(p));
        }
        if let Some(mt) = req.sampling.max_tokens {
            opts.insert("num_predict".into(), json!(mt));
        }
        if !opts.is_empty() {
            body["options"] = serde_json::Value::Object(opts);
        }
    }
    if let Some(schema) = req.output_schema {
        // Newer Ollama (≥ 0.5.x) accepts a JSON schema
        // directly in `format`. Older versions accepted
        // only `format: "json"`. We send the schema; Ollama
        // ignores unknown fields gracefully on older
        // versions, falling through to JSON-mode behaviour.
        body["format"] = schema.clone();
    }
    body
}

fn extract_response(
    parsed: &Value,
    expect_structured: bool,
) -> Result<LlmResponse, RuntimeError> {
    // `/api/chat` non-streaming shape:
    //   { "message": { "role": "assistant", "content": "..." },
    //     "prompt_eval_count": N, "eval_count": N, ... }
    let content = parsed
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(|| RuntimeError::AdapterFailed {
            adapter: "ollama".into(),
            message: "response missing `message.content`".into(),
        })?;

    let usage = extract_usage(parsed);

    if expect_structured {
        let value: Value = serde_json::from_str(content).map_err(|e| {
            RuntimeError::AdapterFailed {
                adapter: "ollama".into(),
                message: format!(
                    "structured response was not valid JSON: {e} (content: {content})"
                ),
            }
        })?;
        Ok(LlmResponse::new(value, usage))
    } else {
        Ok(LlmResponse::new(Value::String(content.to_string()), usage))
    }
}

/// The answer's token counts: `prompt_eval_count` and `eval_count`, on a
/// whole answer and on a stream's last line alike.
fn extract_usage(parsed: &Value) -> TokenUsage {
    let count = |key: &str| parsed.get(key).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let (prompt_tokens, completion_tokens) = (count("prompt_eval_count"), count("eval_count"));
    TokenUsage {
        prompt_tokens,
        completion_tokens,
        total_tokens: prompt_tokens + completion_tokens,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
    }
}

fn message_json(m: &crate::llm::LlmMessage) -> serde_json::Value {
    if m.images.is_empty() { return json!({"role":m.role,"content":m.content}); }
    json!({"role":m.role,"content":m.content,"images":m.images.iter().map(|i| &i.data_base64).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_ollama_prefix() {
        let a = OllamaAdapter::new();
        assert!(a.handles("ollama:llama3.2"));
        assert!(a.handles("ollama:qwen2.5-coder:7b"));
        assert!(!a.handles("llama3.2"));
        assert!(!a.handles("gpt-4o-mini"));
        assert!(!a.handles("claude-opus-4-6"));
    }

    #[test]
    fn extract_handles_message_content() {
        let parsed = json!({
            "message": {"role": "assistant", "content": "hello world"},
            "prompt_eval_count": 12,
            "eval_count": 3
        });
        let r = extract_response(&parsed, false).unwrap();
        assert_eq!(r.value, json!("hello world"));
        assert_eq!(r.usage.prompt_tokens, 12);
        assert_eq!(r.usage.completion_tokens, 3);
        assert_eq!(r.usage.total_tokens, 15);
    }

    #[test]
    fn extract_parses_structured_json_content() {
        let parsed = json!({
            "message": {"role": "assistant", "content": "{\"x\": 42}"},
        });
        let r = extract_response(&parsed, true).unwrap();
        assert_eq!(r.value, json!({"x": 42}));
    }

    #[test]
    fn extract_errors_on_missing_message() {
        let parsed = json!({});
        let err = extract_response(&parsed, false).unwrap_err();
        assert!(matches!(err, RuntimeError::AdapterFailed { .. }));
    }
}
