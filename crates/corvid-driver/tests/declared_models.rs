//! A model declared with its provider and the provider's id for it reaches
//! that provider (embeddings E1). Adapters claimed a model only by its id's
//! prefix, so `route: _ -> fast` reached no provider; now the declaration
//! says which one serves it.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FAST: &str = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\n\
                    prompt brief(notes: String) -> String:\n    route:\n        _ -> fast\n    \"Summarize: {notes}\"\n\n\
                    agent main() -> String:\n    return brief(\"milk\")\n";

fn compile(main: &str) -> Result<corvid_ir::IrFile, Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    compile_to_ir_with_config_at_path(main, &file, None)
        .map_err(|diagnostics| diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect())
}

/// The call goes to OpenAI with the provider's id, and the trace names the
/// model as the program declared it.
#[tokio::test]
async fn a_declared_model_reaches_its_provider_with_the_providers_id() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "Milk."}, "finish_reason": "stop"}]
        })))
        .mount(&server)
        .await;
    let ir = compile(FAST).unwrap_or_else(|e| panic!("{e:#?}"));
    let traces = tempfile::tempdir().unwrap();
    let runtime = corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri())))
        .trace_to(traces.path())
        .build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    assert_eq!(answer.to_string(), "\"Milk.\"");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let received = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&received[0].body).unwrap();
    assert_eq!(body["model"], "gpt-4o-mini");
    let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    assert!(
        events.iter().any(|e| matches!(e, corvid_trace_schema::TraceEvent::LlmCall { model: Some(model), .. } if model == "fast")),
        "the trace names the declared model"
    );
}

/// With the provider's key unset, the call fails naming the key, not as a
/// model no adapter serves.
#[tokio::test]
async fn a_declared_model_without_its_providers_key_names_the_key() {
    let ir = compile(FAST).unwrap_or_else(|e| panic!("{e:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("no key").to_string();
    assert!(error.contains("OPENAI_API_KEY") && error.contains("OpenAI"), "{error}");
}

#[test]
fn a_provider_corvid_does_not_call_or_a_half_declaration_is_refused() {
    let cases = [
        ("model fast:\n    provider: acme\n    name: \"x\"\n", "a model's provider is one of `anthropic`, `openai`"),
        ("model fast:\n    provider: openai\n", "`provider:` needs `name:`"),
        ("model fast:\n    name: \"gpt-4o-mini\"\n", "`name:` needs `provider:`"),
    ];
    for (model, expected) in cases {
        let found = compile(&format!("{model}\nagent main() -> Int:\n    return 1\n")).expect_err("refused");
        assert!(found.iter().any(|e| e.starts_with("[E0904]") && e.contains(expected)), "{model}: {found:#?}");
    }
}
