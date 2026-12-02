//! Declared model routing DM-1: a prompt with `requires: <capability>`
//! chooses among the program's own declared language models, as the model
//! substrate reference shows, priced by their declarations. A `corvid.toml`
//! entry of the same name overrides a declaration. An embedding model, or a
//! model with no provider, is never chosen. A candidate a billed provider
//! serves with no price is refused when the program is checked, never
//! ranked as free.

use corvid_driver::run_ir_with_runtime;
use corvid_runtime::model_declarations::model_declarations;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODELS: &str = "model quick:\n    provider: openai\n    name: \"gpt-4o-mini\"\n    capability: basic\n    input_cost_per_million: $0.15\n    output_cost_per_million: $0.60\n\n\
                      model deep:\n    provider: openai\n    name: \"gpt-4.1\"\n    capability: expert\n    input_cost_per_million: $2\n    output_cost_per_million: $8\n\n\
                      model vectors:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 2\n    capability: expert\n    input_cost_per_million: $0.02\n    output_cost_per_million: $0\n\n\
                      model sketch:\n    capability: expert\n\n";

const PROMPTS: &str = "prompt summarize(text: String) -> String:\n    requires: basic\n    \"Summarize {text}\"\n\n\
                       prompt analyze(text: String) -> String:\n    requires: expert\n    \"Analyze {text}\"\n\n\
                       agent main() -> String:\n    return summarize(\"a long memo\")\n";

fn runtime_for(ir: &corvid_ir::IrFile, builder: corvid_runtime::RuntimeBuilder) -> corvid_runtime::Runtime {
    let runtime = builder.build();
    for declaration in model_declarations(ir) {
        runtime.register_model_declaration(&declaration);
    }
    runtime
}

#[test]
fn a_requires_prompt_chooses_the_cheapest_declared_model_that_meets_it() {
    let ir = corvid_driver::compile_to_ir(&format!("{MODELS}{PROMPTS}")).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = runtime_for(&ir, corvid_runtime::Runtime::builder());
    let pick = |capability: &str| runtime.select_cheapest_model_for_capability(capability, 100, 50).map(|s| s.model).unwrap_or_else(|e| e.to_string());
    assert_eq!(pick("basic"), "quick", "the cheapest that meets basic");
    assert_eq!(
        pick("expert"),
        "deep",
        "the embedding model and the model with no provider are never chosen, however cheap"
    );
}

#[test]
fn a_deployments_entry_of_the_same_name_overrides_the_declaration() {
    let ir = corvid_driver::compile_to_ir(&format!("{MODELS}{PROMPTS}")).unwrap_or_else(|d| panic!("{d:#?}"));
    let builder = corvid_runtime::Runtime::builder().model(corvid_runtime::RegisteredModel::new("quick").provider("openai").capability("standard"));
    let runtime = runtime_for(&ir, builder);
    let picked = runtime.select_cheapest_model_for_capability("standard", 100, 50).unwrap();
    assert_eq!(picked.model, "quick", "the deployment says quick is standard");
    let cost = picked.cost_estimate;
    assert!((cost - (100.0 * 0.15 + 50.0 * 0.60) / 1_000_000.0).abs() < 1e-12, "a deployment entry with no price keeps the declared one: {cost}");
}

/// The chosen model is called through its provider, with the provider's id.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_routed_call_reaches_the_declared_models_provider() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "index": 0, "message": { "role": "assistant", "content": "short" }, "finish_reason": "stop" }]
        })))
        .mount(&server)
        .await;
    let ir = corvid_driver::compile_to_ir(&format!("{MODELS}{PROMPTS}")).unwrap_or_else(|d| panic!("{d:#?}"));
    let builder = corvid_runtime::Runtime::builder().llm(Arc::new(corvid_runtime::OpenAiAdapter::new("sk-test").with_base_url(server.uri())));
    let runtime = runtime_for(&ir, builder);
    let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("routed");
    assert_eq!(answer, corvid_vm::Value::String("short".into()));
    let sent: serde_json::Value = serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    assert_eq!(sent["model"], "gpt-4o-mini", "the provider's id for the declared model `quick`");
}

#[test]
fn an_unpriced_billed_candidate_is_refused_not_ranked_as_free() {
    let source = "model free_ride:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n    capability: basic\n\n\
                  prompt summarize(text: String) -> String:\n    requires: basic\n    \"Summarize {text}\"\n";
    let errors: Vec<String> = match corvid_driver::compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    };
    assert!(errors.iter().any(|e| e.starts_with("[E0261]") && e.contains("free_ride") && e.contains("rank as free")), "{errors:#?}");

    // A model its provider does not bill may go unpriced.
    let local = source.replace("provider: anthropic\n    name: \"claude-haiku-4-5\"", "provider: ollama\n    name: \"llama3.2\"");
    assert!(corvid_driver::compile_to_ir(&local).is_ok());
}
