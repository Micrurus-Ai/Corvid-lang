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
