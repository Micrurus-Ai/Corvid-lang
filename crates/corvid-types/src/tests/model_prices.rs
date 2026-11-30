//! Model prices MP-1: a model's price per million tokens, both or neither,
//! and the retired per-token names refused with what to write instead.

use super::check;
use crate::errors::TypeErrorKind;

fn price_errors(src: &str) -> Vec<(String, String)> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|error| match error.kind {
            TypeErrorKind::ModelFieldInvalid { field, message, .. } => Some((field, message)),
            _ => None,
        })
        .collect()
}

const AGENT: &str = "\nagent main() -> Int:\n    return 0\n";

#[test]
fn a_model_priced_per_million_tokens_checks() {
    let src = format!(
        "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n    input_cost_per_million: $0.15\n    output_cost_per_million: $0.60\n{AGENT}"
    );
    let checked = check(&src);
    assert!(checked.errors.is_empty(), "got {:?}", checked.errors);
}

#[test]
fn a_price_needs_its_pair() {
    let errors = price_errors(&format!("model fast:\n    input_cost_per_million: $0.15\n{AGENT}"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "input_cost_per_million");
    assert!(errors[0].1.contains("also needs `output_cost_per_million`"), "{errors:?}");

    let errors = price_errors(&format!("model fast:\n    output_cost_per_million: $0.60\n{AGENT}"));
    assert!(errors.iter().any(|(_, message)| message.contains("also needs `input_cost_per_million`")), "{errors:?}");
}

#[test]
fn a_price_is_a_dollar_amount() {
    let errors = price_errors(&format!(
        "model fast:\n    input_cost_per_million: 0.15\n    output_cost_per_million: $0.60\n{AGENT}"
    ));
    assert!(
        errors.iter().any(|(field, message)| field == "input_cost_per_million" && message.contains("dollar amount")),
        "{errors:?}"
    );
}

#[test]
fn a_per_token_price_is_refused_with_the_amount_to_write() {
    let errors = price_errors(&format!(
        "model haiku:\n    cost_per_token_in: $0.00000025\n    cost_per_token_out: $0.00000125\n{AGENT}"
    ));
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].1.contains("`input_cost_per_million` with $0.25"), "{errors:?}");
    assert!(errors[1].1.contains("`output_cost_per_million` with $1.25"), "{errors:?}");
}

fn budgeted_call_to(model: &str) -> String {
    format!(
        "{model}\nprompt answer(q: String) -> String:\n    route:\n        true -> fast\n    \"Answer {{q}}\"\n\n\
         @budget($0.50)\nagent main(q: String) -> String:\n    return answer(q)\n"
    )
}

fn unpriced(src: &str) -> Vec<(String, String, String)> {
    check(src)
        .errors
        .into_iter()
        .filter_map(|error| match error.kind {
            TypeErrorKind::BudgetModelUnpriced { agent, prompt, model } => Some((agent, prompt, model)),
            _ => None,
        })
        .collect()
}

/// A budget cannot hold a call whose cost is unknown: a `@budget` agent
/// that can reach a billed model with no price does not compile (MP-2).
#[test]
fn a_budget_that_reaches_an_unpriced_billed_model_does_not_compile() {
    let found = unpriced(&budgeted_call_to("model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n"));
    assert_eq!(found, vec![("main".to_string(), "answer".to_string(), "fast".to_string())]);
    let error = check(&budgeted_call_to("model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n"))
        .errors
        .into_iter()
        .find(|error| matches!(error.kind, TypeErrorKind::BudgetModelUnpriced { .. }))
        .unwrap();
    assert_eq!(error.kind.code(), "E0256");
    assert!(error.kind.hint().unwrap().contains("input_cost_per_million"));
}

#[test]
fn a_priced_or_unbilled_model_under_a_budget_compiles() {
    let priced = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n    input_cost_per_million: $0.15\n    output_cost_per_million: $0.60\n";
    assert_eq!(unpriced(&budgeted_call_to(priced)), vec![]);
    let local = "model fast:\n    provider: ollama\n    name: \"llama3.2\"\n";
    assert_eq!(unpriced(&budgeted_call_to(local)), vec![]);
    let free = "model fast:\n    provider: openai_compat\n    name: \"local-llm\"\n    input_cost_per_million: $0\n    output_cost_per_million: $0\n";
    assert_eq!(unpriced(&budgeted_call_to(free)), vec![]);
}

/// Without a budget there is nothing to hold, so an unpriced model compiles;
/// its cost is recorded as unknown instead (MP-3).
#[test]
fn an_unpriced_model_without_a_budget_compiles() {
    let src = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\nprompt answer(q: String) -> String:\n    route:\n        true -> fast\n    \"Answer {q}\"\n\nagent main(q: String) -> String:\n    return answer(q)\n";
    assert_eq!(unpriced(src), vec![]);
}

/// A helper's prompt counts: the check walks the budget's whole call tree.
#[test]
fn a_helpers_unpriced_model_counts_toward_the_callers_budget() {
    let src = "model fast:\n    provider: anthropic\n    name: \"claude-haiku\"\n\nprompt answer(q: String) -> String:\n    route:\n        true -> fast\n    \"Answer {q}\"\n\nagent helper(q: String) -> String:\n    return answer(q)\n\n@budget($1.00)\nagent main(q: String) -> String:\n    return helper(q)\n";
    assert_eq!(unpriced(src), vec![("main".to_string(), "answer".to_string(), "fast".to_string())]);
}
