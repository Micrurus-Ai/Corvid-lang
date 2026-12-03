//! A prompt that calls functions runs on an Anthropic model: the turn's
//! functions go out as Anthropic tools, a `tool_use` answer runs the
//! function, and its result goes back as a `tool_result` block, until the
//! model answers with text (AI breadth: native Anthropic tool use).

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PROGRAM: &str = "prompt triage(text: String, lookup: (String) -> String) -> String:\n    \"Triage {text}\"\n\n\
                       agent main() -> String:\n    return triage(\"order 7 never came\", fn (order) -> \"shipped yesterday\")\n";

#[tokio::test]
async fn an_anthropic_model_calls_the_prompts_function_and_answers_from_its_result() {
    let server = MockServer::start().await;
    // The first turn asks for `lookup("7")`; the next answers with text.
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [
                {"type": "text", "text": "Let me check."},
                {"type": "tool_use", "id": "toolu_01", "name": "lookup", "input": {"order": "7"}}
            ],
            "stop_reason": "tool_use",
            "usage": {"input_tokens": 20, "output_tokens": 8}
        })))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "It shipped yesterday."}],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 40, "output_tokens": 6}
        })))
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::AnthropicAdapter::new("sk-test").with_base_url(server.uri())))
        .default_model("claude-haiku-4-5")
        .build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    assert_eq!(answer.to_string(), "\"It shipped yesterday.\"");

    let received = server.received_requests().await.unwrap();
    assert_eq!(received.len(), 2, "two turns");
    let first: serde_json::Value = serde_json::from_slice(&received[0].body).unwrap();
    assert_eq!(first["tools"][0]["name"], "lookup", "the function goes out as an Anthropic tool: {first}");
    assert!(first["tools"][0]["input_schema"]["properties"].get("order").is_some(), "{first}");

    let second: serde_json::Value = serde_json::from_slice(&received[1].body).unwrap();
    let messages = second["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3, "the prompt, the model's call, and the result: {second}");
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"][1], json!({"type": "tool_use", "id": "toolu_01", "name": "lookup", "input": {"order": "7"}}));
    assert_eq!(messages[2]["role"], "user");
    assert_eq!(messages[2]["content"][0]["type"], "tool_result");
    assert_eq!(messages[2]["content"][0]["tool_use_id"], "toolu_01");
    assert!(messages[2]["content"][0]["content"].as_str().unwrap().contains("shipped yesterday"), "{second}");
}
