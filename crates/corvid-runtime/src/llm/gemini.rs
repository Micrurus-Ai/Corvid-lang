//! Google Gemini adapter.
//!
//! Speaks `POST /v1beta/models/<model>:generateContent?key=<api-key>`
//! against `https://generativelanguage.googleapis.com`. Auth is via
//! query-parameter API key (Gemini's standard for the simple key-based
//! tier; Application Default Credentials live behind a separate code
//! path we do not ship yet).
//!
//! Model spec convention: any `gemini-*` model name in `CORVID_MODEL`
//! routes here. Examples: `gemini-2.0-flash`, `gemini-1.5-pro`.
//!
//! Structured output: Corvid sends `responseMimeType: "application/json"`
//! and the reply schema as `responseJsonSchema`, the field that takes JSON
//! Schema. `responseSchema` takes Gemini's own OpenAPI-style subset, which
//! has no `additionalProperties`, type lists or `const`, all of which
//! Corvid's schemas use. Not yet checked against the live API (a billed
//! key); the roadmap's live check covers it.
//!
//! Streaming (`:streamGenerateContent`) sends the request a whole call
//! sends, with its usage on the last chunk.
//!
//! Out of scope: function-calling,
//! grounding, system instructions beyond what's pre-pended to the user
//! message, multi-modal inputs.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse, TokenUsage};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::time::Duration;

pub const GEMINI_DEFAULT_BASE: &str = "https://generativelanguage.googleapis.com";

pub struct GeminiAdapter {
    api_key: String,
    base_url: String,
    client: reqwest::Client,
}

impl GeminiAdapter {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: GEMINI_DEFAULT_BASE.to_string(),
            client: build_client(&crate::http_trust::HttpTrust::built_in_only()),
        }
    }

    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base_url = base.into();
        crate::known_secrets::note_address(&self.base_url);
        self
    }

    /// Trust the certificate authorities `trust` names besides the
    /// built-in roots.
    pub fn trusting(mut self, trust: &crate::http_trust::HttpTrust) -> Self {
        self.client = build_client(trust);
        self
    }
}

fn build_client(trust: &crate::http_trust::HttpTrust) -> reqwest::Client {
    trust
        .client_builder()
        .timeout(Duration::from_secs(60))
        .build()
        .expect("reqwest client builds with default config")
}

/// Whether Gemini serves `model`. The one test, read by this adapter and
/// by the provider table.
pub fn handles_model(model: &str) -> bool {
    model.starts_with("gemini-")
}

impl LlmAdapter for GeminiAdapter {
    fn name(&self) -> &str {
        "gemini"
    }

    fn handles(&self, model: &str) -> bool {
        handles_model(model)
    }

    fn trusting(&self, trust: &crate::http_trust::HttpTrust) -> Option<std::sync::Arc<dyn LlmAdapter>> {
        let adapter = GeminiAdapter { api_key: self.api_key.clone(), base_url: self.base_url.clone(), client: build_client(trust) };
        Some(std::sync::Arc::new(adapter))
    }

    /// The answer as it streams, with its usage on the last chunk, from the
    /// same request a whole call sends. A typed stream's items are passed on
    /// as the JSON text is written (typed prompt streams TS-3); any other
    /// structured answer is read whole.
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
            let url = format!(
                "{}/v1beta/models/{}:streamGenerateContent?alt=sse&key={}",
                self.base_url.trim_end_matches('/'),
                req.model,
                self.api_key
            );
            let resp = self
                .client
                .post(&url)
                .header("content-type", "application/json")
                .json(&super::written_order::NameBeforeContents(&request_body(req)))
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "gemini".into(),
                    message: crate::http_trust::send_failure(e, "POST"),
                })?;
            let status = resp.status();
            if !status.is_success() {
                let body_text = resp.text().await.unwrap_or_default();
                return Err(RuntimeError::AdapterFailed {
                    adapter: "gemini".into(),
                    message: format!("HTTP {status}: {body_text}"),
                });
            }
            let raw: crate::llm::LlmChunkStream = Box::pin(async_stream::try_stream! {
                let lines = super::sse::response_lines(resp, "gemini");
                futures::pin_mut!(lines);
                // Each event carries the usage so far; the last one's is
                // the answer's. The stream ends when the answer does.
                let mut usage = TokenUsage::default();
                while let Some(line) = lines.next().await {
                    let line = line?;
                    let Some(data) = super::sse::sse_data(&line) else { continue };
                    let Ok(event) = serde_json::from_str::<Value>(data.trim()) else { continue };
                    if event.get("usageMetadata").is_some() {
                        usage = extract_usage(&event);
                    }
                    if let Some(text) = event["candidates"][0]["content"]["parts"][0]["text"].as_str() {
                        if !text.is_empty() {
                            yield crate::llm::LlmStreamChunk { delta: text.to_string(), done: false, usage: None, confidence: None };
                        }
                    }
                }
                yield crate::llm::LlmStreamChunk { delta: String::new(), done: true, usage: Some(usage), confidence: None };
            });
            if items {
                return Ok(super::item_relay::relay_items(raw, Box::new(Ok), "gemini"));
            }
            Ok(raw)
        })
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let url = format!(
                "{}/v1beta/models/{}:generateContent?key={}",
                self.base_url.trim_end_matches('/'),
                req.model,
                self.api_key
            );

            let body = request_body(req);

            let resp = self
                .client
                .post(&url)
                .header("content-type", "application/json")
                .json(&super::written_order::NameBeforeContents(&body))
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "gemini".into(),
                    message: crate::http_trust::send_failure(e, "POST"),
                })?;

            let status = resp.status();
            let body_text = resp.text().await.map_err(|e| RuntimeError::AdapterFailed {
                adapter: "gemini".into(),
                message: format!("reading response body failed: {}", crate::library_error::message(&e)),
            })?;
            if !status.is_success() {
                return Err(RuntimeError::AdapterFailed {
                    adapter: "gemini".into(),
                    message: format!("HTTP {status}: {body_text}"),
                });
            }

            let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
                RuntimeError::AdapterFailed {
                    adapter: "gemini".into(),
                    message: format!("response body is not JSON: {e} (body: {body_text})"),
                }
            })?;
            extract_response(&parsed, req.output_schema.is_some())
        })
    }
}

/// The request body a call and a stream both send: the conversation, the
/// system instruction, the reply schema and the sampling settings.
fn request_body(req: &LlmRequestRef<'_>) -> Value {
    // Multi-message form (46b): system messages become
    // systemInstruction; user stays `user`, assistant maps
    // to Gemini's `model` role.
    let contents: serde_json::Value = if req.messages.is_empty() {
        json!([{"role": "user", "parts": [{"text": req.rendered}]}])
    } else {
        serde_json::Value::Array(
            req.messages
                .iter()
                .filter(|m| m.role != "system")
                .map(message_json)
                .collect(),
        )
    };
    let mut body = json!({ "contents": contents });
    let system: Vec<&str> = req
        .messages
        .iter()
        .filter(|m| m.role == "system")
        .map(|m| m.content.as_str())
        .collect();
    if !system.is_empty() {
        body["systemInstruction"] =
            json!({"parts": [{"text": system.join("\n\n")}]});
    }
    if let Some(schema) = &req.output_schema {
        body["generationConfig"] = json!({
            "responseMimeType": "application/json",
            "responseJsonSchema": schema,
        });
    }
    // Sampling (46a): merge into generationConfig without
    // clobbering the schema keys above.
    {
        let cfg = body["generationConfig"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let mut cfg = cfg;
        if let Some(t) = req.sampling.temperature {
            cfg.insert("temperature".into(), json!(t));
        }
        if let Some(p) = req.sampling.top_p {
            cfg.insert("topP".into(), json!(p));
        }
        if let Some(mt) = req.sampling.max_tokens {
            cfg.insert("maxOutputTokens".into(), json!(mt));
        }
        if !cfg.is_empty() {
            body["generationConfig"] = serde_json::Value::Object(cfg);
        }
    }
    body
}

fn extract_response(
    parsed: &Value,
    expect_structured: bool,
) -> Result<LlmResponse, RuntimeError> {
    // Gemini shape:
    //   { "candidates": [
    //       {"content": {"parts": [{"text": "..."}], "role": "model"},
    //        "finishReason": ..., ...}
    //     ],
    //     "usageMetadata": {"promptTokenCount": N, "candidatesTokenCount": N, "totalTokenCount": N}
    //   }
    let text = parsed
        .get("candidates")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(|p| p.as_array())
        .and_then(|arr| arr.first())
        .and_then(|p| p.get("text"))
        .and_then(|t| t.as_str())
        .ok_or_else(|| RuntimeError::AdapterFailed {
            adapter: "gemini".into(),
            message: "response missing `candidates[0].content.parts[0].text`".into(),
        })?;

    let usage = extract_usage(parsed);

    if expect_structured {
        let value: Value = serde_json::from_str(text).map_err(|e| {
            RuntimeError::AdapterFailed {
                adapter: "gemini".into(),
                message: format!(
                    "structured response was not valid JSON: {e} (content: {text})"
                ),
            }
        })?;
        Ok(LlmResponse::new(value, usage))
    } else {
        Ok(LlmResponse::new(Value::String(text.to_string()), usage))
    }
}

fn extract_usage(parsed: &Value) -> TokenUsage {
    let meta = parsed.get("usageMetadata");
    let prompt_tokens = meta
        .and_then(|m| m.get("promptTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let completion_tokens = meta
        .and_then(|m| m.get("candidatesTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let total_tokens = meta
        .and_then(|m| m.get("totalTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or((prompt_tokens + completion_tokens) as u64)
        as u32;
    // Gemini 2.5 caches implicitly and reports what it read.
    let cache_read_tokens = meta
        .and_then(|m| m.get("cachedContentTokenCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    TokenUsage {
        prompt_tokens,
        completion_tokens,
        total_tokens,
        cache_read_tokens,
        cache_write_tokens: 0,
    }
}

fn message_json(m: &crate::llm::LlmMessage) -> serde_json::Value {
    let role = if m.role == "assistant" { "model" } else { "user" };
    let mut parts = vec![json!({"text":m.content})];
    parts.extend(m.images.iter().map(|image| json!({
        "inlineData":{"mimeType":image.media_type,"data":image.data_base64}
    })));
    json!({"role":role, "parts":parts})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_gemini_prefix_only() {
        let a = GeminiAdapter::new("k");
        assert!(a.handles("gemini-2.0-flash"));
        assert!(a.handles("gemini-1.5-pro"));
        assert!(!a.handles("gpt-4o-mini"));
        assert!(!a.handles("claude-opus-4-6"));
        assert!(!a.handles("ollama:llama3.2"));
    }

    #[test]
    fn extract_text_and_usage() {
        let parsed = json!({
            "candidates": [
                {"content": {"role": "model", "parts": [{"text": "hello"}]}}
            ],
            "usageMetadata": {
                "promptTokenCount": 7,
                "candidatesTokenCount": 1,
                "totalTokenCount": 8
            }
        });
        let r = extract_response(&parsed, false).unwrap();
        assert_eq!(r.value, json!("hello"));
        assert_eq!(r.usage.total_tokens, 8);
    }

    #[test]
    fn extract_parses_structured_json() {
        let parsed = json!({
            "candidates": [
                {"content": {"role": "model", "parts": [{"text": "{\"k\": 1}"}]}}
            ]
        });
        let r = extract_response(&parsed, true).unwrap();
        assert_eq!(r.value, json!({"k": 1}));
    }
}
