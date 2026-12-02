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

/// What a cached prompt to `model` costs and sends (AI breadth B6c), the
/// fake Anthropic server answering that it wrote 1,200 tokens to the cache.
async fn run_priced(model_block: &str, catalog: Option<corvid_runtime::RegisteredModel>) -> (Result<String, String>, usize, f64) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "Brief."}],
            "usage": {"input_tokens": 4, "output_tokens": 2, "cache_creation_input_tokens": 1200}
        })))
        .mount(&server)
        .await;
    let main = format!(
        "{model_block}prompt brief(notes: String) -> String:\n    route:\n        _ -> haiku\n    with provider_cache\n    \"Follow the house style. Summarize: {{notes}}\"\n\n\
         agent main() -> String:\n    return brief(\"milk\")\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, &main).unwrap();
    let ir = compile_to_ir_with_config_at_path(&main, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let mut builder = corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::AnthropicAdapter::new("sk-test").with_base_url(server.uri())));
    if let Some(model) = catalog {
        builder = builder.model(model);
    }
    let runtime = builder.build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.map(|v| v.to_string()).map_err(|e| e.to_string());
    let sent = server.received_requests().await.unwrap().len();
    let cost = runtime
        .llm_usage_records()
        .iter()
        .map(|record| record.cost_usd)
        .reduce(|total, cost| total.checked_add(&cost).expect("an exact total"))
        .map_or(0.0, |total| total.to_float());
    (answer, sent, cost)
}

const HAIKU: &str = "model haiku:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n    input_cost_per_million: $1\n    output_cost_per_million: $5\n";

/// Cache writes are charged at their declared price, the rest of the prompt
/// at the input price.
#[tokio::test]
async fn a_cache_write_is_charged_its_declared_price() {
    let block = format!("{HAIKU}    cache_write_cost_per_million: $1.25\n\n");
    let (answer, sent, cost) = run_priced(&block, None).await;
    assert_eq!(answer.unwrap(), "\"Brief.\"");
    assert_eq!(sent, 1);
    let expected = (4.0 * 1.0 + 1200.0 * 1.25 + 2.0 * 5.0) / 1_000_000.0;
    assert!((cost - expected).abs() < 1e-12, "{cost} != {expected}");
}

/// A declared price with no cache write price does not compile under
/// `with provider_cache`, because the write could not be charged.
#[test]
fn caching_a_model_priced_without_a_write_price_does_not_compile() {
    let main = format!(
        "{HAIKU}\nprompt brief(notes: String) -> String:\n    route:\n        _ -> haiku\n    with provider_cache\n    \"Follow the house style. Summarize: {{notes}}\"\n\nagent main() -> String:\n    return brief(\"milk\")\n"
    );
    let found = errors(&main);
    assert!(found.iter().any(|e| e.starts_with("[E0254]") && e.contains("without `cache_write_cost_per_million`")), "{found:#?}");
    let unpriced = "model haiku:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n\nprompt brief(notes: String) -> String:\n    route:\n        _ -> haiku\n    with provider_cache\n    \"Follow the house style. Summarize: {notes}\"\n\nagent main() -> String:\n    return brief(\"milk\")\n";
    assert_eq!(errors(unpriced), Vec::<String>::new(), "an unpriced model charges nothing anyway");
    let alone = "model haiku:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n    cache_write_cost_per_million: $1.25\n\nagent main() -> Int:\n    return 1\n";
    assert!(errors(alone).iter().any(|e| e.contains("prices part of a call's prompt")), "a cache price needs the model's prices");
}

/// A price only `corvid.toml` gives is checked before the call instead:
/// nothing is sent.
#[tokio::test]
async fn a_catalog_price_without_a_write_price_is_refused_before_the_call() {
    let block = "model haiku:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n\n";
    let catalog = corvid_runtime::RegisteredModel::new("haiku").cost_per_token_in(0.000001).cost_per_token_out(0.000005);
    let (answer, sent, _) = run_priced(block, Some(catalog)).await;
    let error = answer.unwrap_err();
    assert!(error.contains("without `cache_write_cost_per_million`"), "{error}");
    assert_eq!(sent, 0, "nothing was sent");
}

#[test]
fn a_cache_read_with_no_declared_price_is_charged_the_input_price() {
    let usage = corvid_runtime::llm::TokenUsage { prompt_tokens: 1000, completion_tokens: 0, cache_read_tokens: 800, ..Default::default() };
    let plain = corvid_runtime::CallPrices::per_token(0.000001, 0.0, None, None).unwrap();
    assert_eq!(plain.cost(usage).unwrap().to_float(), 0.001);
    let cheaper = corvid_runtime::CallPrices::per_token(0.000001, 0.0, Some(0.0000001), None).unwrap();
    assert_eq!(cheaper.cost(usage).unwrap().to_float(), 0.00028, "200 fresh at $1 a million and 800 read at $0.10, exactly");
}
