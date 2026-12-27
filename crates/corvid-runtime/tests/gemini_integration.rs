//! Integration tests for `GeminiAdapter` against a wiremock server: the
//! request shape for a typed answer and the JSON read back.

use corvid_runtime::{GeminiAdapter, LlmAdapter, LlmRequest};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A typed prompt sends its schema as `responseJsonSchema`, the field that
/// takes JSON Schema, since Corvid's schemas use `additionalProperties`,
/// type lists and `const`, which `responseSchema` does not have; the answer
/// is the JSON text the model wrote.
#[tokio::test]
async fn a_typed_answer_sends_its_json_schema_and_reads_the_json_back() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"parts": [{"text": "{\"stars\": 4, \"note\": null}"}], "role": "model"}}],
            "usageMetadata": {"promptTokenCount": 5, "candidatesTokenCount": 7, "totalTokenCount": 12}
        })))
        .mount(&server)
        .await;
    let adapter = GeminiAdapter::new("test-key").with_base_url(server.uri());
    let schema = json!({
        "type": "object",
        "properties": {"stars": {"type": "integer"}, "note": {"type": ["string", "null"]}},
        "required": ["stars"],
        "additionalProperties": false
    });
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "judge".into(),
        model: "gemini-2.5-flash".into(),
        rendered: "Judge it.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: Some(schema.clone()),
    };
    let resp = adapter.call(&req.as_ref()).await.expect("adapter call");
    assert_eq!(resp.value, json!({"stars": 4, "note": null}));
    let received = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&received[0].body).unwrap();
    let config = &body["generationConfig"];
    assert_eq!(config["responseMimeType"], "application/json");
    assert_eq!(config["responseJsonSchema"], schema);
    assert!(config.get("responseSchema").is_none(), "{config}");
}

/// Gemini caches implicitly; the prompt tokens it read from the cache are
/// kept beside the total.
#[tokio::test]
async fn cached_content_tokens_are_read_from_the_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"parts": [{"text": "hi"}], "role": "model"}}],
            "usageMetadata": {"promptTokenCount": 3000, "candidatesTokenCount": 2, "totalTokenCount": 3002, "cachedContentTokenCount": 2048}
        })))
        .mount(&server)
        .await;
    let adapter = GeminiAdapter::new("test-key").with_base_url(server.uri());
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "greet".into(),
        model: "gemini-2.5-flash".into(),
        rendered: "Hi.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: None,
    };
    let usage = adapter.call(&req.as_ref()).await.expect("adapter call").usage;
    assert_eq!((usage.prompt_tokens, usage.cache_read_tokens), (3000, 2048));
}

/// Gemini takes its key in the address's query. A call that cannot reach
/// the server says so without printing the address's query, so the key
/// never reaches an error, a log or a trace.
#[tokio::test]
async fn a_failed_send_does_not_print_the_key() {
    // A port nothing listens on: the connection is refused.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let adapter = GeminiAdapter::new("fake-gemini-key-for-a-test").with_base_url(base);
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "judge".into(),
        model: "gemini-2.5-flash".into(),
        rendered: "Judge it.".into(),
        args: vec![],
        sampling: Default::default(),
        messages: Vec::new(),
        output_schema: None,
    };
    let error = adapter.call(&req.as_ref()).await.expect_err("nothing listens there").to_string();
    assert!(error.contains("HTTP send failed"), "the failure is reported: {error}");
    assert!(!error.contains("fake-gemini-key-for-a-test"), "the error printed the key");
    let streamed = adapter.stream(&req.as_ref()).await.err().expect("nothing listens there").to_string();
    assert!(!streamed.contains("fake-gemini-key-for-a-test"), "the stream's error printed the key");
}
