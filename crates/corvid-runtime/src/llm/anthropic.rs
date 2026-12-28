//! Anthropic Messages API adapter.
//!
//! Speaks `POST /v1/messages` directly — no Anthropic SDK on the path.
//! Structured output is requested as JSON output held to the schema
//! (`output_config.format`), and for a shape that cannot say, via the
//! `tool_use` mechanism, with the call left to the model: we declare a
//! synthetic tool whose `input_schema` matches the prompt's return type
//! and read the call's input as the result. The model is never forced to
//! call it, which current Claude models refuse.
//!
//! Auth: `x-api-key` header. Version: pinned to the latest stable
//! API version we've validated against (`anthropic-version: 2023-06-01`).
//!
//! SSE streaming shipped in slice 46d. Out of scope (deferred):
//! prompt caching, vision, batch.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::time::Duration;

/// Default base URL. Tests override via `with_base_url`.
pub const ANTHROPIC_DEFAULT_BASE: &str = "https://api.anthropic.com";

/// Anthropic API version header value.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Default max tokens cap. Most use cases fit; per-call override is future work.
const DEFAULT_MAX_TOKENS: u32 = 4096;

pub struct AnthropicAdapter {
    pub(super) api_key: String,
    pub(super) base_url: String,
    pub(super) client: reqwest::Client,
}

impl AnthropicAdapter {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: ANTHROPIC_DEFAULT_BASE.to_string(),
            client: build_client(&crate::http_trust::HttpTrust::built_in_only()),
        }
    }

    /// Override the base URL — used by integration tests that point the
    /// adapter at a `wiremock` server.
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

/// Whether Anthropic serves `model`. The one test, read by this adapter
/// and by the provider table.
pub fn handles_model(model: &str) -> bool {
    model.starts_with("claude-")
}

impl LlmAdapter for AnthropicAdapter {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn handles(&self, model: &str) -> bool {
        handles_model(model)
    }

    fn trusting(&self, trust: &crate::http_trust::HttpTrust) -> Option<std::sync::Arc<dyn LlmAdapter>> {
        let adapter = AnthropicAdapter { api_key: self.api_key.clone(), base_url: self.base_url.clone(), client: build_client(trust) };
        Some(std::sync::Arc::new(adapter))
    }

    /// The answer as it streams, with its usage on the last chunk. A typed
    /// stream's items arrive as the tool input is written
    /// (`input_json_delta`), passed on through the item relay (typed prompt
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
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                return Ok(Box::pin(futures::stream::once(async move {
                    Ok(crate::llm::LlmStreamChunk { delta: text, done: true, usage: Some(resp.usage), confidence: None })
                })) as crate::llm::LlmChunkStream);
            }
            let url = format!("{}/v1/messages", self.base_url.trim_end_matches('/'));
            let mut body = build_request_body(req)?;
            body["stream"] = json!(true);
            let resp = self
                .client
                .post(&url)
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", ANTHROPIC_VERSION)
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "anthropic".into(),
                    message: crate::http_trust::send_failure(e, "POST"),
                })?;
            let status = resp.status();
            if !status.is_success() {
                let body_text = resp.text().await.unwrap_or_default();
                return Err(RuntimeError::AdapterFailed {
                    adapter: "anthropic".into(),
                    message: format!("HTTP {status}: {body_text}"),
                });
            }
            let fail = |message: String| RuntimeError::AdapterFailed { adapter: "anthropic".into(), message };
            let raw: crate::llm::LlmChunkStream = Box::pin(async_stream::try_stream! {
                let lines = super::sse::response_lines(resp, "anthropic");
                futures::pin_mut!(lines);
                // Prompt tokens arrive at the start, answer tokens near the end.
                let mut usage = crate::llm::TokenUsage::default();
                while let Some(line) = lines.next().await {
                    let line = line?;
                    let Some(data) = super::sse::sse_data(&line) else { continue };
                    let Ok(event) = serde_json::from_str::<Value>(data.trim()) else { continue };
                    match event["type"].as_str() {
                        Some("message_start") => usage = extract_usage(&event["message"]),
                        Some("content_block_delta") => {
                            let delta = &event["delta"];
                            let text = delta["text"].as_str().or_else(|| delta["partial_json"].as_str()).unwrap_or_default();
                            if !text.is_empty() {
                                yield crate::llm::LlmStreamChunk { delta: text.to_string(), done: false, usage: None, confidence: None };
                            }
                        }
                        Some("message_delta") => {
                            if let Some(answered) = event["usage"]["output_tokens"].as_u64() {
                                usage.completion_tokens = answered as u32;
                                usage.total_tokens = usage.prompt_tokens + usage.completion_tokens;
                            }
                        }
                        Some("message_stop") => {
                            yield crate::llm::LlmStreamChunk { delta: String::new(), done: true, usage: Some(usage.clone()), confidence: None };
                            return;
                        }
                        Some("error") => {
                            Err(fail(event["error"]["message"].as_str().unwrap_or("provider stream error").to_string()))?;
                        }
                        _ => {}
                    }
                }
                Err(fail("the provider's stream ended before `message_stop`".to_string()))?;
            });
            if items {
                // Each item is turned back from the strict form it was
                // asked for in, as a whole answer is.
                let item = req.output_schema.and_then(super::item_relay::item_schema).cloned().unwrap_or(Value::Null);
                return Ok(super::item_relay::relay_items(raw, Box::new(move |value| super::openai_strict::answer_from_openai(&item, value)), "anthropic"));
            }
            Ok(raw)
        })
    }

    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let url = format!("{}/v1/messages", self.base_url.trim_end_matches('/'));
            let body = build_request_body(req)?;
            let resp = self
                .client
                .post(&url)
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", ANTHROPIC_VERSION)
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| RuntimeError::AdapterFailed {
                    adapter: "anthropic".into(),
                    message: crate::http_trust::send_failure(e, "POST"),
                })?;

            let status = resp.status();
            let body_text = resp.text().await.map_err(|e| RuntimeError::AdapterFailed {
                adapter: "anthropic".into(),
                message: format!("reading response body failed: {}", crate::library_error::message(&e)),
            })?;

            if !status.is_success() {
                return Err(RuntimeError::AdapterFailed {
                    adapter: "anthropic".into(),
                    message: format!("HTTP {status}: {body_text}"),
                });
            }

            let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
                RuntimeError::AdapterFailed {
                    adapter: "anthropic".into(),
                    message: format!("response body is not JSON: {e} (body: {body_text})"),
                }
            })?;
            answer_from_message(req, &parsed)
        })
    }

    fn batch(&self) -> Option<&dyn crate::llm::batch::BatchApi> {
        Some(self)
    }

    /// Function calling, live and through Message Batches alike
    /// (`anthropic_tools`).
    fn supports_tool_turns(&self) -> bool {
        true
    }
}

/// A message's answer to `req`, read through the request's schema: one
/// reading for an ordinary call and a batch's answer alike.
pub(super) fn answer_from_message(req: &LlmRequestRef<'_>, parsed: &Value) -> Result<LlmResponse, RuntimeError> {
    // A function-calling turn that asks for calls answers with them.
    if req.tool_turn.is_some() {
        if let Some(message) = super::anthropic_tools::tool_call_message(parsed) {
            return Ok(LlmResponse::new(message, extract_usage(parsed)));
        }
    }
    let mut response = extract_response(parsed, req.output_schema.is_some())?;
    if let Some(schema) = &req.output_schema {
        response.value = super::openai_strict::answer_from_openai(schema, response.value)
            .map_err(|message| RuntimeError::AdapterFailed { adapter: "anthropic".into(), message })?;
    }
    Ok(response)
}

pub(super) fn build_request_body(req: &LlmRequestRef<'_>) -> Result<Value, RuntimeError> {
    // Multi-message form (46b): system messages become Anthropic's
    // top-level `system` string (concatenated if several); user and
    // assistant messages become the messages array.
    let (system, messages): (Option<String>, Value) = if req.messages.is_empty() {
        (None, json!([{"role": "user", "content": req.rendered}]))
    } else {
        let system: Vec<&str> = req
            .messages
            .iter()
            .filter(|m| m.role == "system")
            .map(|m| m.content.as_str())
            .collect();
        let arr: Vec<Value> = req
            .messages
            .iter()
            .filter(|m| m.role != "system")
            .map(message_json)
            .collect();
        (
            if system.is_empty() {
                None
            } else {
                Some(system.join("\n\n"))
            },
            Value::Array(arr),
        )
    };
    let mut body = json!({
        "model": req.model,
        "max_tokens": req.sampling.max_tokens.unwrap_or(u64::from(DEFAULT_MAX_TOKENS)),
        "messages": messages,
    });
    if let Some(system) = system {
        body["system"] = json!(system);
    }
    mark_cache_point(&mut body, req.cache_point);
    if let Some(t) = req.sampling.temperature {
        body["temperature"] = json!(t);
    }
    if let Some(p) = req.sampling.top_p {
        body["top_p"] = json!(p);
    }

    if let Some(schema) = &req.output_schema {
        // A typed answer is asked for as JSON output held to the schema
        // (`output_config.format`). It accepts the same subset of JSON
        // Schema as OpenAI's strict mode (every object closed, `anyOf` for
        // a choice, no tuples or numeric limits), so the one rewrite serves
        // both, and the answer is turned back the same way.
        //
        // It replaces a tool the model was forced to call. Current Claude
        // models refuse a forced call (`tool_choice: type "tool" and "any"
        // are not supported for this model`, live check 2026-12-14), which
        // failed every typed prompt on them.
        let sent = super::openai_strict::for_openai(&super::object_root::object_rooted(schema));
        if sent.strict {
            body["output_config"] = json!({ "format": { "type": "json_schema", "schema": sent.schema } });
        } else {
            // A shape strict output cannot say (a map's values): the model
            // is shown the shape as a tool and asked to call it. It may
            // choose not to; then there is no answer to read, and the call
            // fails saying so. The answer is decoded against the declared
            // type either way.
            let tool_name = format!("respond_with_{}", req.prompt);
            body["tools"] = json!([
                {
                    "name": tool_name,
                    "description": format!(
                        "Respond by calling this tool with the structured result for prompt `{}`. Always answer by calling it.",
                        req.prompt
                    ),
                    "input_schema": sent.schema,
                }
            ]);
            body["tool_choice"] = json!({ "type": "auto" });
        }
    }
    // A function-calling turn: its functions as tools, and the turns so far
    // after the prompt's own messages (`anthropic_tools`).
    if let Some(turn) = req.tool_turn {
        body["tools"] = super::anthropic_tools::tools(turn);
        if turn.final_answer_only {
            body["tool_choice"] = json!({ "type": "none" });
        }
        let history = super::anthropic_tools::history(turn)?;
        body["messages"].as_array_mut().expect("the messages array").extend(history);
    }

    Ok(body)
}

fn extract_response(parsed: &Value, expect_structured: bool) -> Result<LlmResponse, RuntimeError> {
    let content = parsed
        .get("content")
        .and_then(|v| v.as_array())
        .ok_or_else(|| RuntimeError::AdapterFailed {
            adapter: "anthropic".into(),
            message: "response missing `content` array".into(),
        })?;

    let usage = extract_usage(parsed);

    if expect_structured {
        // Asked for as a tool: the call's input is the answer.
        for block in content {
            if block.get("type").and_then(|t| t.as_str()) == Some("tool_use") {
                if let Some(input) = block.get("input") {
                    return Ok(LlmResponse::new(input.clone(), usage));
                }
            }
        }
        // Asked for as JSON output: the text is the answer, written as JSON.
        let written: String = content
            .iter()
            .filter(|block| block.get("type").and_then(|t| t.as_str()) == Some("text"))
            .filter_map(|block| block.get("text").and_then(|t| t.as_str()))
            .collect();
        if written.trim().is_empty() {
            let why = parsed.get("stop_reason").and_then(|reason| reason.as_str()).unwrap_or("unknown");
            return Err(RuntimeError::AdapterFailed {
                adapter: "anthropic".into(),
                message: format!("the model gave no structured answer (stop reason: {why})"),
            });
        }
        let answer = serde_json::from_str::<Value>(written.trim()).map_err(|error| RuntimeError::AdapterFailed {
            adapter: "anthropic".into(),
            message: format!("the model's structured answer is not JSON: {error}"),
        })?;
        Ok(LlmResponse::new(answer, usage))
    } else {
        // Unstructured: concatenate all text blocks.
        let mut buf = String::new();
        for block in content {
            if block.get("type").and_then(|t| t.as_str()) == Some("text") {
                if let Some(text) = block.get("text").and_then(|t| t.as_str()) {
                    buf.push_str(text);
                }
            }
        }
        Ok(LlmResponse::new(Value::String(buf), usage))
    }
}

/// Pull token-usage out of an Anthropic response. Shape:
///   `{"usage": {"input_tokens": N, "output_tokens": N}}`
/// Note Anthropic uses `input_tokens`/`output_tokens` whereas OpenAI
/// uses `prompt_tokens`/`completion_tokens` — same concept,
/// different field names. Returns zeros when the provider doesn't
/// include the block (unusual but possible on edge cases).
fn extract_usage(parsed: &Value) -> crate::llm::TokenUsage {
    let usage = parsed.get("usage");
    let prompt_tokens = usage
        .and_then(|u| u.get("input_tokens"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let completion_tokens = usage
        .and_then(|u| u.get("output_tokens"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let count = |key: &str| usage.and_then(|u| u.get(key)).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let cache_read_tokens = count("cache_read_input_tokens");
    let cache_write_tokens = count("cache_creation_input_tokens");
    // Anthropic counts cached prompt tokens apart from `input_tokens`;
    // `prompt_tokens` holds every prompt token, as OpenAI's does.
    let prompt_tokens = prompt_tokens + cache_read_tokens + cache_write_tokens;
    crate::llm::TokenUsage {
        prompt_tokens,
        completion_tokens,
        total_tokens: prompt_tokens + completion_tokens,
        cache_read_tokens,
        cache_write_tokens,
    }
}

/// Ask Anthropic to cache the prompt's fixed text (`with provider_cache`,
/// AI breadth B6b): the system text, or the user message's first `bytes`,
/// becomes a text block marked `cache_control`. Anthropic caches only what
/// is marked, and only from about 1,024 tokens on; the usage it reports
/// says what was written and read.
fn mark_cache_point(body: &mut Value, point: Option<crate::llm::CachePoint>) {
    let cached = |text: &str| json!({"type": "text", "text": text, "cache_control": {"type": "ephemeral"}});
    match point {
        None => {}
        Some(crate::llm::CachePoint::AfterSystem) => {
            if let Some(system) = body.get("system").and_then(Value::as_str).map(str::to_string) {
                body["system"] = json!([cached(&system)]);
            }
        }
        Some(crate::llm::CachePoint::AfterPrefix { bytes }) => {
            let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else { return };
            let Some(turn) = messages.iter_mut().rev().find(|m| m["role"] == "user") else { return };
            let parts = match turn["content"].take() {
                Value::String(text) => vec![json!({"type": "text", "text": text})],
                Value::Array(parts) => parts,
                other => {
                    turn["content"] = other;
                    return;
                }
            };
            let mut out = Vec::with_capacity(parts.len() + 1);
            let mut split = false;
            for part in parts {
                let text = part.get("text").and_then(Value::as_str).filter(|_| part["type"] == "text" && !split);
                match text {
                    Some(text) if bytes <= text.len() && text.is_char_boundary(bytes) => {
                        let (prefix, rest) = text.split_at(bytes);
                        out.push(cached(prefix));
                        if !rest.is_empty() {
                            out.push(json!({"type": "text", "text": rest}));
                        }
                        split = true;
                    }
                    _ => out.push(part),
                }
            }
            turn["content"] = Value::Array(out);
        }
    }
}

fn message_json(m: &crate::llm::LlmMessage) -> serde_json::Value {
    if m.images.is_empty() { return json!({"role":m.role,"content":m.content}); }
    let mut parts = vec![json!({"type":"text","text":m.content})];
    parts.extend(m.images.iter().map(|image| json!({"type":"image","source":{
        "type":"base64","media_type":image.media_type,"data":image.data_base64
    }})));
    json!({"role":m.role,"content":parts})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::LlmRequest;

    fn request(rendered: &str, messages: Vec<crate::llm::LlmMessage>, cache_point: Option<crate::llm::CachePoint>) -> LlmRequest {
        LlmRequest {
            output_type: None,
            cache_point,
            declared_in: None,
            prompt: "brief".into(),
            model: "claude-haiku-4-5".into(),
            rendered: rendered.into(),
            args: vec![],
            sampling: Default::default(),
            messages,
            output_schema: None,
        }
    }

    fn message(role: &str, content: &str) -> crate::llm::LlmMessage {
        crate::llm::LlmMessage { role: role.into(), content: content.into(), images: Vec::new() }
    }

    /// `with provider_cache` marks the end of the fixed text, which is all
    /// Anthropic caches: the system text, or the template's text before its
    /// first placeholder, split from the rest of the user message.
    #[test]
    fn the_fixed_text_is_marked_for_the_cache() {
        let ephemeral = json!({"type": "ephemeral"});
        let body = build_request_body(
            &request("", vec![message("system", "Long rules."), message("user", "Q?")], Some(crate::llm::CachePoint::AfterSystem)).as_ref(),
        ).unwrap();
        assert_eq!(body["system"], json!([{"type": "text", "text": "Long rules.", "cache_control": ephemeral}]));

        let body = build_request_body(
            &request("Rules: be brief. Notes: milk", vec![], Some(crate::llm::CachePoint::AfterPrefix { bytes: "Rules: be brief. Notes: ".len() })).as_ref(),
        ).unwrap();
        assert_eq!(
            body["messages"][0]["content"],
            json!([
                {"type": "text", "text": "Rules: be brief. Notes: ", "cache_control": ephemeral},
                {"type": "text", "text": "milk"}
            ])
        );

        let body = build_request_body(&request("Rules. milk", vec![], None).as_ref()).unwrap();
        assert_eq!(body["messages"][0]["content"], "Rules. milk", "no declaration, no marking");
    }

    #[test]
    fn handles_only_claude_prefixed_models() {
        let a = AnthropicAdapter::new("k");
        assert!(a.handles("claude-opus-4-6"));
        assert!(a.handles("claude-haiku-4-5"));
        assert!(!a.handles("gpt-4o-mini"));
        assert!(!a.handles(""));
    }

    /// A typed answer is asked for as JSON output held to the schema, with
    /// no tool and no forced call: current Claude models refuse a forced
    /// call, which failed every typed prompt on them (live, 2026-12-14).
    #[test]
    fn a_typed_answer_is_asked_for_as_json_output_held_to_the_schema() {
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "decide".into(),
            model: "claude-opus-4-6".into(),
            rendered: "decide pls".into(),
            args: vec![],
            sampling: Default::default(),
            messages: Vec::new(),
            output_schema: Some(json!({
                "type": "object",
                "properties": {"x": {"type": "boolean"}},
                "required": ["x"],
            })),
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert_eq!(body["model"], "claude-opus-4-6");
        assert_eq!(body["messages"][0]["content"], "decide pls");
        assert_eq!(
            body["output_config"]["format"],
            json!({"type": "json_schema", "schema": {
                "type": "object",
                "properties": {"x": {"type": "boolean"}},
                "required": ["x"],
                "additionalProperties": false,
            }})
        );
        assert!(body.get("tools").is_none() && body.get("tool_choice").is_none(), "{body}");
    }

    /// A shape strict output cannot say (a map's values) is shown as a
    /// tool the model may call. It is never forced.
    #[test]
    fn a_shape_json_output_cannot_say_is_a_tool_the_model_may_call() {
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "tally".into(),
            model: "claude-sonnet-5-5".into(),
            rendered: "count them".into(),
            args: vec![],
            sampling: Default::default(),
            messages: Vec::new(),
            output_schema: Some(json!({"type": "object", "additionalProperties": {"type": "integer"}})),
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert!(body.get("output_config").is_none(), "{body}");
        assert_eq!(body["tools"][0]["name"], "respond_with_tally");
        assert_eq!(body["tool_choice"], json!({"type": "auto"}));
    }

    /// The answer to JSON output is text written as JSON; thinking the
    /// model did first is not part of it. A variant's fields, asked for as
    /// an object per position, come back as the array every reader expects.
    #[test]
    fn a_json_output_answer_is_read_from_its_text_and_turned_back() {
        use corvid_public_json::schema;
        let step = schema::sum(vec![
            schema::variant("Step", "Say", vec![json!({"type": "string"})]),
            schema::variant("Step", "Stop", vec![]),
        ]);
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "next".into(),
            model: "claude-sonnet-5-5".into(),
            rendered: "what next".into(),
            args: vec![],
            sampling: Default::default(),
            messages: Vec::new(),
            output_schema: Some(step),
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert!(body["output_config"]["format"]["schema"].is_object(), "a choice can be said strictly: {body}");
        let answered = json!({
            "stop_reason": "end_turn",
            "content": [
                {"type": "thinking", "thinking": "They want a greeting."},
                {"type": "text", "text": "{\"value\": {\"tag\": \"variant\", \"type\": \"Step\", \"variant\": \"Say\", \"fields\": {\"item_0\": \"hello\"}}}"}
            ]
        });
        let response = answer_from_message(&req.as_ref(), &answered).unwrap();
        assert_eq!(response.value, json!({"tag": "variant", "type": "Step", "variant": "Say", "fields": ["hello"]}));
    }

    #[test]
    fn body_builds_message_array_with_system_extraction() {
        // Slice 46b: system messages become the top-level `system`
        // string; user/assistant stay in the messages array.
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "ask".into(),
            model: "claude-opus-4-6".into(),
            rendered: "[system] Be terse.
[user] hi".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: vec![
                crate::llm::LlmMessage {
                    images: Vec::new(),
                    role: "system".into(),
                    content: "Be terse.".into(),
                },
                crate::llm::LlmMessage {
                    images: Vec::new(),
                    role: "user".into(),
                    content: "hi".into(),
                },
            ],
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert_eq!(body["system"], json!("Be terse."));
        assert_eq!(body["messages"], json!([{"role": "user", "content": "hi"}]));
    }

    #[test]
    fn body_carries_sampling_params() {
        // Slice 46a: temperature/top_p pass through; max_tokens
        // replaces the adapter default.
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "chat".into(),
            model: "claude-opus-4-6".into(),
            rendered: "say hi".into(),
            args: vec![],
            output_schema: None,
            sampling: crate::llm::SamplingParams {
                temperature: Some(0.2),
                top_p: Some(0.9),
                max_tokens: Some(512),
            },
            messages: Vec::new(),
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert_eq!(body["temperature"], json!(0.2));
        assert_eq!(body["top_p"], json!(0.9));
        assert_eq!(body["max_tokens"], json!(512));
    }

    #[test]
    fn body_omits_sampling_when_default() {
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "chat".into(),
            model: "claude-opus-4-6".into(),
            rendered: "say hi".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert!(body.get("temperature").is_none());
        assert!(body.get("top_p").is_none());
        assert_eq!(body["max_tokens"], json!(u64::from(DEFAULT_MAX_TOKENS)));
    }

    #[test]
    fn body_omits_tools_when_no_schema() {
        let req = LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "chat".into(),
            model: "claude-opus-4-6".into(),
            rendered: "say hi".into(),
            args: vec![],
            sampling: Default::default(),
            messages: Vec::new(),
            output_schema: None,
        };
        let body = build_request_body(&req.as_ref()).unwrap();
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());
    }

    #[test]
    fn extract_picks_tool_use_input_for_structured() {
        let parsed = json!({
            "content": [
                {"type": "tool_use", "id": "x", "name": "respond_with_decide",
                 "input": {"should_refund": true}}
            ]
        });
        let resp = extract_response(&parsed, true).unwrap();
        assert_eq!(resp.value, json!({"should_refund": true}));
    }

    #[test]
    fn extract_concatenates_text_blocks_for_unstructured() {
        let parsed = json!({
            "content": [
                {"type": "text", "text": "hello "},
                {"type": "text", "text": "world"}
            ]
        });
        let resp = extract_response(&parsed, false).unwrap();
        assert_eq!(resp.value, json!("hello world"));
    }

    #[test]
    fn a_structured_answer_that_is_not_json_or_is_missing_is_an_error_saying_so() {
        let words = json!({"content": [{"type": "text", "text": "I would rather not."}]});
        let err = extract_response(&words, true).unwrap_err();
        assert!(matches!(&err, RuntimeError::AdapterFailed { message, .. } if message.contains("is not JSON")), "{err:?}");

        let nothing = json!({"stop_reason": "refusal", "content": []});
        let err = extract_response(&nothing, true).unwrap_err();
        assert!(matches!(&err, RuntimeError::AdapterFailed { message, .. } if message.contains("stop reason: refusal")), "{err:?}");
    }
}
