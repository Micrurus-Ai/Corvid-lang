//! Typed prompt streams TS-3: a `Stream<T>` prompt on a hosted model is
//! sent as a streaming request for `{"items": [...]}`, and each provider's
//! stream (OpenAI, Anthropic's tool input, Gemini, Ollama) is read through
//! the one reader into the items, held to `T`, in order. The answer here is
//! split inside items, as a provider's pieces are.

use corvid_driver::run_ir_with_runtime;
use serde_json::{json, Value};
use std::sync::Arc;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const PROGRAM: &str = "type Issue:\n    line: Int\n    message: String\n\n\
                       prompt review(code: String) -> Stream<Issue>:\n    \"List the problems in {code}\"\n\n\
                       agent main() -> String:\n    seen = \"\"\n    for issue in review(\"x = 1\"):\n        \
                       seen = seen + issue.line.to_string() + \":\" + issue.message + \";\"\n    return seen\n";

/// The answer, in the pieces a provider sends it.
const PIECES: [&str; 4] = [r#"{"items": [{"line": 3, "mes"#, r#"sage": "unused"}, {"li"#, r#"ne": 7, "message": "shadowed"}"#, "]}"];

async fn served(body: String, content_type: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", content_type).set_body_raw(body, content_type))
        .mount(&server)
        .await;
    server
}

async fn answer(adapter: Arc<dyn corvid_runtime::LlmAdapter>, model: &str) -> Value {
    let ir = corvid_driver::compile_to_ir(PROGRAM).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().llm(adapter).default_model(model).build();
    match run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("runs") {
        corvid_vm::Value::String(text) => json!(text.to_string()),
        other => panic!("a String, got {other:?}"),
    }
}

async fn sent(server: &MockServer) -> Value {
    serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap()
}

const EXPECTED: &str = "3:unused;7:shadowed;";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openai_streams_a_typed_answer_as_items() {
    let mut body: String = PIECES.iter().map(|piece| format!("data: {}\n\n", json!({ "choices": [{ "delta": { "content": piece } }] }))).collect();
    body.push_str(&format!("data: {}\n\ndata: [DONE]\n\n", json!({ "choices": [], "usage": { "prompt_tokens": 5, "completion_tokens": 9 } })));
    let server = served(body, "text/event-stream").await;
    let adapter = Arc::new(corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri()));
    assert_eq!(answer(adapter, "gpt-4o-mini").await, json!(EXPECTED));
    let request = sent(&server).await;
    assert_eq!(request["stream"], true);
    assert_eq!(request["response_format"]["json_schema"]["schema"]["required"], json!(["items"]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn anthropic_streams_a_typed_answer_as_items() {
    let event = |value: Value| format!("event: {}\ndata: {value}\n\n", value["type"].as_str().unwrap());
    let mut body = event(json!({ "type": "message_start", "message": { "usage": { "input_tokens": 5, "output_tokens": 1 } } }));
    body.push_str(&event(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } })));
    for piece in PIECES {
        body.push_str(&event(json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": piece } })));
    }
    body.push_str(&event(json!({ "type": "message_delta", "usage": { "output_tokens": 9 } })));
    body.push_str(&event(json!({ "type": "message_stop" })));
    let server = served(body, "text/event-stream").await;
    let adapter = Arc::new(corvid_runtime::AnthropicAdapter::new("sk-test").with_base_url(server.uri()));
    assert_eq!(answer(adapter, "claude-haiku-4-5").await, json!(EXPECTED));
    let request = sent(&server).await;
    assert_eq!(request["stream"], true);
    assert_eq!(request["output_config"]["format"]["schema"]["required"], json!(["items"]));
    assert!(request.get("tools").is_none(), "no tool is declared for a typed answer: {request}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gemini_streams_a_typed_answer_as_items_with_its_sampling() {
    let mut body: String = PIECES
        .iter()
        .map(|piece| format!("data: {}\n\n", json!({ "candidates": [{ "content": { "parts": [{ "text": piece }] } }] })))
        .collect();
    body.push_str(&format!("data: {}\n\n", json!({ "candidates": [], "usageMetadata": { "promptTokenCount": 5, "candidatesTokenCount": 9 } })));
    let server = served(body, "text/event-stream").await;
    let adapter = Arc::new(corvid_runtime::GeminiAdapter::new("key").with_base_url(server.uri()));
    assert_eq!(answer(adapter, "gemini-2.0-flash").await, json!(EXPECTED));
    let request = sent(&server).await;
    assert_eq!(request["generationConfig"]["responseJsonSchema"]["required"], json!(["items"]), "the stream sends the request a whole call sends: {request}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ollama_streams_a_typed_answer_as_items() {
    let mut body: String = PIECES.iter().map(|piece| format!("{}\n", json!({ "message": { "content": piece }, "done": false }))).collect();
    body.push_str(&format!("{}\n", json!({ "message": { "content": "" }, "done": true, "prompt_eval_count": 5, "eval_count": 9 })));
    let server = served(body, "application/x-ndjson").await;
    let adapter = Arc::new(corvid_runtime::OllamaAdapter::new().with_base_url(server.uri()));
    assert_eq!(answer(adapter, "ollama:llama3.2").await, json!(EXPECTED));
    let request = sent(&server).await;
    assert_eq!((request["stream"].clone(), request["format"]["required"].clone()), (json!(true), json!(["items"])));
}
