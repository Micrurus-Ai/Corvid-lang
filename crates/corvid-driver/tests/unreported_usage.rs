//! A billed provider that reports no token usage: the call is recorded as
//! of unknown cost, never a known $0, and a budget is charged a bound by
//! bytes, never less than the call can cost. Before, the ledger recorded
//! $0 and the budget charged the prompt at characters over four and the
//! reply at nothing.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const REPLY: &str = "A reply of forty characters, give or tk.";

/// A model at $1,000,000 a million tokens each way, so each token costs $1
/// and a charge reads as a token count.
const MODEL: &str = "model haiku:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n    input_cost_per_million: $1000000\n    output_cost_per_million: $1000000\n\n";

async fn run(main: &str) -> (Result<String, String>, corvid_runtime::Runtime) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "content": [{"type": "text", "text": REPLY}] })))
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
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.map(|v| v.to_string()).map_err(|e| e.to_string());
    (answer, runtime)
}

fn program(budget: &str) -> String {
    format!(
        "{MODEL}prompt brief(notes: String) -> String:\n    route:\n        _ -> haiku\n    \"Summarize: {{notes}}\"\n\n\
         {budget}agent main() -> String:\n    return brief(\"milk\")\n"
    )
}

#[tokio::test]
async fn an_unreported_billed_call_is_recorded_as_unknown_never_zero() {
    let (answer, runtime) = run(&program("")).await;
    answer.expect("runs");
    let records = runtime.llm_usage_records();
    assert_eq!(records.len(), 1);
    assert!(!records[0].cost_known, "no usage from a billed provider is an unknown cost: {:?}", records[0]);
}

/// The prompt `Summarize: "milk"` and the 40-byte reply bound the call's
/// tokens by their bytes: at $1 a token, a budget one dollar under that
/// stops the run and a budget of exactly it fits. The old charge was the
/// prompt's characters over four and nothing for the reply.
#[tokio::test]
async fn a_budget_is_charged_a_bound_by_bytes() {
    let bound = "Summarize: \"milk\"".len() + REPLY.len();
    let (answer, _) = run(&program(&format!("@budget(${})\n", bound - 1))).await;
    let error = answer.expect_err("a budget a dollar under the bound stops the run");
    assert!(error.contains(&format!("used ${bound}")), "charged the bound by bytes: {error}");
    let (answer, _) = run(&program(&format!("@budget(${bound})\n"))).await;
    assert!(answer.is_ok(), "the bound fits a budget of exactly it: {answer:?}");
}
