//! `@budget` holds an agent to its priced bound at compile time (model
//! prices MP-4c): its model calls at their declared prices, as the contract
//! publishes them. A budget the bound is over does not compile; an unknown
//! bound is left to the run's own check.

use corvid_driver::compile_to_ir;

const PROGRAM: &str = r#"model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

prompt summarize(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Summarize: {text}"

@budget(BUDGET)
agent brief(text: String where len_between(1, 100)) -> String:
    first = summarize(text)
    return summarize(text)
"#;

fn errors(budget: &str) -> Vec<String> {
    match compile_to_ir(&PROGRAM.replace("BUDGET", budget)) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// Two calls of at most 693 input and 200 output tokens at $1 and $5 a
/// million: $0.003386. A budget below it does not compile, and the error
/// names the bound, the budget and the prompt.
#[test]
fn a_budget_below_the_priced_bound_does_not_compile() {
    let found = errors("$0.003");
    assert!(
        found.iter().any(|m| m.contains("$0.003386") && m.contains("$0.003") && m.contains("summarize")),
        "{found:#?}"
    );
}

#[test]
fn a_budget_at_or_above_the_priced_bound_compiles() {
    assert_eq!(errors("$0.003386"), Vec::<String>::new(), "the bound exactly");
    assert_eq!(errors("$0.01"), Vec::<String>::new());
}

/// With no `max_tokens` the bound is unknown: the program compiles, and the
/// run's budget check holds it.
#[test]
fn an_unknown_bound_is_left_to_the_run() {
    let unbounded = PROGRAM.replace("    with max_tokens 200\n", "").replace("BUDGET", "$0.000001");
    assert!(compile_to_ir(&unbounded).is_ok(), "an unknown bound is not refused at compile time");
}
