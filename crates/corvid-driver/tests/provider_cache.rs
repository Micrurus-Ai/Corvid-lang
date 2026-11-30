//! `with provider_cache` (AI breadth B6b): a prompt declares that the
//! provider may keep its fixed text, its `system:` messages or the template
//! before its first placeholder, in its prompt cache. Anthropic caches only
//! what is marked, so the request marks that point; a prompt with no fixed
//! text is refused (`E0248`).

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn errors(main: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    match compile_to_ir_with_config_at_path(main, &file, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

async fn sent_body(main: &str) -> serde_json::Value {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "Brief."}],
            "usage": {"input_tokens": 4, "output_tokens": 2, "cache_creation_input_tokens": 1200}
        })))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    let ir = compile_to_ir_with_config_at_path(main, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::AnthropicAdapter::new("sk-test").with_base_url(server.uri())))
        .default_model("claude-haiku-4-5")
        .build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    assert_eq!(answer.to_string(), "\"Brief.\"");
    let received = server.received_requests().await.unwrap();
    serde_json::from_slice(&received[0].body).unwrap()
}

/// The template's text before its first placeholder is marked for the
/// cache, and the rest of the message follows it unmarked.
#[tokio::test]
async fn a_template_prompt_marks_its_text_before_the_first_placeholder() {
    let main = "prompt brief(notes: String) -> String:\n    with provider_cache\n    \"Follow the house style. Summarize: {notes}\"\n\n\
                agent main() -> String:\n    return brief(\"milk\")\n";
    let body = sent_body(main).await;
    assert_eq!(
        body["messages"][0]["content"],
        json!([
            {"type": "text", "text": "Follow the house style. Summarize: ", "cache_control": {"type": "ephemeral"}},
            {"type": "text", "text": "\"milk\""}
        ])
    );
}

/// A prompt with a `system:` message marks the end of its system text.
#[tokio::test]
async fn a_prompt_with_system_messages_marks_the_system_text() {
    let main = "prompt brief(notes: String) -> String:\n    with provider_cache\n    system: \"Follow the house style.\"\n    user: \"Summarize: {notes}\"\n\n\
                agent main() -> String:\n    return brief(\"milk\")\n";
    let body = sent_body(main).await;
    assert_eq!(body["system"], json!([{"type": "text", "text": "Follow the house style.", "cache_control": {"type": "ephemeral"}}]));
    assert_eq!(body["messages"][0]["content"], "Summarize: \"milk\"");
}

/// Without the declaration nothing is marked: caching is the author's
/// choice, never assumed.
#[tokio::test]
async fn without_the_declaration_nothing_is_marked() {
    let main = "prompt brief(notes: String) -> String:\n    \"Follow the house style. Summarize: {notes}\"\n\n\
                agent main() -> String:\n    return brief(\"milk\")\n";
    let body = sent_body(main).await;
    assert_eq!(body["messages"][0]["content"], "Follow the house style. Summarize: \"milk\"");
    assert!(!body.to_string().contains("cache_control"), "{body}");
}

#[test]
fn a_prompt_with_no_fixed_text_is_refused() {
    let found = errors("prompt echo(notes: String) -> String:\n    with provider_cache\n    \"{notes}\"\n\nagent main() -> String:\n    return echo(\"x\")\n");
    assert!(found.iter().any(|e| e.starts_with("[E0248]") && e.contains("begins with a placeholder")), "{found:#?}");
    let found = errors("prompt echo(notes: String) -> String:\n    with provider_cache\n    user: \"Say {notes}\"\n\nagent main() -> String:\n    return echo(\"x\")\n");
    assert!(found.iter().any(|e| e.starts_with("[E0248]") && e.contains("no `system:` message")), "{found:#?}");
}
