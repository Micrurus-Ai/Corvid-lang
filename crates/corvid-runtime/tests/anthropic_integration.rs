//! Integration tests for `AnthropicAdapter` against a wiremock server.
//! Proves request shape, header presence, and structured-output extraction
//! without touching the real Anthropic API.

use corvid_runtime::{AnthropicAdapter, LlmAdapter, LlmRequest};
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn a_structured_call_asks_for_json_output_and_reads_it() {
    let server = MockServer::start().await;

    let response = ResponseTemplate::new(200).set_body_json(json!({
        "id": "msg_test",
        "type": "message",
        "role": "assistant",
        "content": [
            {
                "type": "text",
                "text": "{\"should_refund\": true, \"reason\": \"legit complaint\"}"
            }
        ],
        "model": "claude-haiku-4-5",
        "stop_reason": "end_turn"
    }));

    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("anthropic-version", "2023-06-01"))
        .and(header("x-api-key", "sk-test-anthropic"))
        .respond_with(response)
        .mount(&server)
        .await;

    let adapter =
        AnthropicAdapter::new("sk-test-anthropic").with_base_url(server.uri());
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "decide".into(),
        model: "claude-haiku-4-5".into(),
        rendered: "Decide.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: Some(json!({
            "type": "object",
            "properties": {
                "should_refund": {"type": "boolean"},
                "reason": {"type": "string"}
            },
            "required": ["should_refund", "reason"],
            "additionalProperties": false
        })),
    };

    let resp = adapter.call(&req.as_ref()).await.expect("adapter call");
    assert_eq!(
        resp.value,
        json!({"should_refund": true, "reason": "legit complaint"})
    );

    // Inspect the request the adapter actually sent.
    let received = server.received_requests().await.unwrap();
    assert_eq!(received.len(), 1);
    let body: serde_json::Value =
        serde_json::from_slice(&received[0].body).expect("request body is JSON");
    assert_eq!(body["model"], "claude-haiku-4-5");
    assert_eq!(body["messages"][0]["content"], "Decide.");
    // A typed answer is asked for as JSON output held to the schema. No
    // tool is declared and none is forced: current Claude models refuse a
    // forced call.
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert_eq!(body["output_config"]["format"]["schema"]["required"], json!(["reason", "should_refund"]));
    assert!(body.get("tools").is_none() && body.get("tool_choice").is_none(), "{body}");
}

#[tokio::test]
async fn unstructured_call_concatenates_text_blocks() {
    let server = MockServer::start().await;
    let response = ResponseTemplate::new(200).set_body_json(json!({
        "content": [
            {"type": "text", "text": "hello "},
            {"type": "text", "text": "world"}
        ]
    }));
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(response)
        .mount(&server)
        .await;

    let adapter = AnthropicAdapter::new("k").with_base_url(server.uri());
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "chat".into(),
        model: "claude-haiku-4-5".into(),
        rendered: "say hi".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: None,
    };
    let resp = adapter.call(&req.as_ref()).await.unwrap();
    assert_eq!(resp.value, json!("hello world"));
}

#[tokio::test]
async fn http_error_surfaces_as_adapter_failed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(401).set_body_string("unauthorized"))
        .mount(&server)
        .await;

    let adapter = AnthropicAdapter::new("bad").with_base_url(server.uri());
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "x".into(),
        model: "claude-haiku-4-5".into(),
        rendered: "".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: None,
    };
    let err = adapter.call(&req.as_ref()).await.unwrap_err();
    let msg = format!("{err}");
    assert!(msg.contains("anthropic"));
    assert!(msg.contains("401"));
}

#[tokio::test]
async fn streams_sse_deltas_incrementally() {
    // Slice 46d: real SSE parsing — three content_block_delta
    // events + message_stop become three deltas and a done marker.
    use futures::StreamExt;
    let server = MockServer::start().await;
    let sse_body = concat!(
        "event: message_start
",
        "data: {\"type\":\"message_start\"}
",
        "
",
        "event: content_block_delta
",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hel\"}}
",
        "
",
        "event: content_block_delta
",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"lo \"}}
",
        "
",
        "event: content_block_delta
",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"world\"}}
",
        "
",
        "event: message_stop
",
        "data: {\"type\":\"message_stop\"}
",
    );
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(sse_body, "text/event-stream"),
        )
        .mount(&server)
        .await;

    let adapter = AnthropicAdapter::new("sk-test").with_base_url(server.uri());
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "chat".into(),
        model: "claude-haiku-4-5".into(),
        rendered: "say hi".into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: Vec::new(),
    };
    let req_ref = req.as_ref();
    let mut stream = adapter.stream(&req_ref).await.expect("stream setup");
    let mut deltas = Vec::new();
    let mut done = false;
    while let Some(item) = stream.next().await {
        let chunk = item.expect("chunk ok");
        if !chunk.delta.is_empty() {
            deltas.push(chunk.delta.clone());
        }
        if chunk.done {
            done = true;
            break;
        }
    }
    assert_eq!(deltas, vec!["Hel", "lo ", "world"]);
    assert!(done, "message_stop must yield a done chunk");
}

/// A structured answer must be an object, so a prompt answering a list is
/// asked for `{"value": ...}` and its answer is the list itself.
#[tokio::test]
async fn a_non_object_answer_is_asked_for_inside_an_object_and_taken_back_out() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "{\"value\": [3, 5, 8]}"}],
            "stop_reason": "end_turn"
        })))
        .mount(&server)
        .await;
    let adapter = AnthropicAdapter::new("sk-test-anthropic").with_base_url(server.uri());
    let list = json!({"type": "array", "items": {"type": "integer"}});
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "primes".into(),
        model: "claude-haiku-4-5".into(),
        rendered: "Three numbers.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: Some(list.clone()),
    };
    let resp = adapter.call(&req.as_ref()).await.expect("adapter call");
    assert_eq!(resp.value, json!([3, 5, 8]));
    let received = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&received[0].body).unwrap();
    let sent = &body["output_config"]["format"]["schema"];
    assert_eq!(sent["type"], "object");
    assert_eq!(sent["properties"]["value"], list);
}

/// Anthropic counts cached prompt tokens apart from `input_tokens`; the
/// prompt total holds all of them, as OpenAI's does, with the reads and
/// writes kept beside it.
#[tokio::test]
async fn cache_reads_and_writes_are_read_from_the_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "hi"}],
            "usage": {"input_tokens": 12, "output_tokens": 3, "cache_read_input_tokens": 1500, "cache_creation_input_tokens": 200}
        })))
        .mount(&server)
        .await;
    let adapter = AnthropicAdapter::new("sk-test-anthropic").with_base_url(server.uri());
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "greet".into(),
        model: "claude-haiku-4-5".into(),
        rendered: "Hi.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: None,
    };
    let usage = adapter.call(&req.as_ref()).await.expect("adapter call").usage;
    assert_eq!((usage.prompt_tokens, usage.cache_read_tokens, usage.cache_write_tokens), (1712, 1500, 200));
    assert_eq!(usage.total_tokens, 1715);
}
