//! A model's own `max_tokens` bounds an answer as a prompt's `with
//! max_tokens` does, so an agent whose every model declares one has its
//! `@budget` checked while compiling: a budget too small is refused, and
//! one with a model that declares no limit is still said to be unchecked,
//! naming that model.

use corvid_driver::{compile_checked_at_path, compile_to_application_contract_and_plan, CompileResult};

/// At most 691 tokens in at $1 a million and 200 out at $5: $0.001691.
fn program(budget: &str, second_model: &str, arms: &str) -> String {
    format!(
        r#"model small:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5
    max_tokens: 200

{second_model}
prompt shorten(text: String where len_between(1, 100)) -> String:
    route:
{arms}
    "Shorten: {{text}}"

@budget({budget})
agent brief(text: String where len_between(1, 100)) -> String:
    return shorten(text)

agent main() -> String:
    return "ready"
"#
    )
}

fn checked(source: &str) -> CompileResult {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.cor");
    std::fs::write(&path, source).unwrap();
    compile_checked_at_path(source, &path, None).0
}

const ONLY_SMALL: &str = "        _ -> small";

#[test]
fn a_budget_over_the_bound_is_checked_and_no_longer_warns() {
    for budget in ["$0.05", "$0.001691"] {
        let result = checked(&program(budget, "", ONLY_SMALL));
        assert!(result.ok(), "{:#?}", result.diagnostics);
        assert!(result.warnings.iter().all(|warning| warning.code != "W0252"), "{:#?}", result.warnings);
    }
}

#[test]
fn a_budget_under_the_bound_is_refused() {
    let result = checked(&program("$0.00169", "", ONLY_SMALL));
    assert_eq!(result.diagnostics.len(), 1, "{:#?}", result.diagnostics);
    let message = &result.diagnostics[0].message;
    assert!(message.contains("with its model calls priced at their declared prices (prompts: shorten)"), "{message}");
}

#[test]
fn a_model_with_no_limit_is_named_in_the_warning() {
    let large = "model large:\n    provider: anthropic\n    name: \"claude-sonnet-4-5\"\n    input_cost_per_million: $3\n    output_cost_per_million: $15\n";
    let arms = "        text == \"long\" -> large\n        _ -> small";
    let result = checked(&program("$0.05", large, arms));
    assert!(result.ok(), "{:#?}", result.diagnostics);
    let warning = result.warnings.iter().find(|warning| warning.code == "W0252").expect("the budget is not checked");
    assert!(warning.message.contains("neither has model large"), "{}", warning.message);
    assert!(!warning.message.contains("model small"), "{}", warning.message);
}

/// A prompt that names a model its program imports carries that model's
/// limit, so its reply is bounded.
#[test]
fn an_imported_models_limit_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let models = "model shared:\n    input_cost_per_million: $1\n    output_cost_per_million: $5\n    max_tokens: 200\n\npublic prompt shorten(flag: Bool) -> String:\n    route:\n        _ -> shared\n    \"Shorten {flag}\"\n";
    std::fs::write(dir.path().join("models.cor"), models).unwrap();
    let source = "import \"./models.cor\" use shorten\n\npublic agent main() -> String:\n    return shorten(true)\n";
    let path = dir.path().join("app.cor");
    std::fs::write(&path, source).unwrap();
    let (_, plan) = compile_to_application_contract_and_plan(source, path.to_str().unwrap(), "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let plan = serde_json::to_value(&plan.costs["main"]).unwrap().to_string();
    assert!(plan.contains("\"output_tokens\":200"), "{plan}");
    assert!(!plan.contains("no_max_tokens"), "{plan}");
}
