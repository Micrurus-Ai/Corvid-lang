//! A `@budget` the compiler cannot check is said, on the budget's own
//! line, with each reason in the words the application contract publishes
//! for the same bound, so a clean build never reads as a budget that was
//! checked. The budget is still held while the program runs.

use corvid_driver::{analyze_with_open_sources, compile_checked_at_path, compile_to_application_contract_with_config};

/// `draft` has no `max_tokens`, places text with no longest length, and
/// runs on the deployment's default model: three reasons its bound is
/// unknown. `summarize` is bounded and priced.
const PROGRAM: &str = r#"model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

prompt draft(text: String) -> String:
    "Draft {text}"

prompt summarize(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Summarize: {text}"

public @budget($0.05)
agent loose(text: String) -> String:
    return draft(text)

public @budget($1.00)
agent tight(text: String where len_between(1, 100)) -> String:
    return summarize(text)

agent main() -> String:
    return "ready"
"#;

fn written(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let path = dir.path().join("app.cor");
    std::fs::write(&path, PROGRAM).unwrap();
    path
}

/// The reasons the contract publishes for `loose`'s bound.
fn contract_reasons() -> Vec<String> {
    let contract = compile_to_application_contract_with_config(PROGRAM, "app.cor", "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let loose = contract.agents.iter().find(|agent| agent.name == "loose").expect("loose is public");
    let cost = loose.capabilities.cost.as_ref().expect("a cost");
    assert!(cost.bound_usd.is_none(), "{cost:?}");
    cost.unknown_because.iter().map(|reason| reason.message.clone()).collect()
}

#[test]
fn a_budget_with_no_bound_is_said_with_the_contract_s_reasons() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir);
    let (checked, ir) = compile_checked_at_path(PROGRAM, &path, None);
    assert!(ir.is_some(), "a warning never stops a program: {:#?}", checked.diagnostics);
    let budgets: Vec<_> = checked.warnings.iter().filter(|warning| warning.code == "W0252").collect();
    assert_eq!(budgets.len(), 1, "only `loose` cannot be checked: {budgets:#?}");
    let warning = budgets[0];
    assert!(warning.message.starts_with("the $0.05 budget of agent `loose` is not checked while compiling"), "{}", warning.message);
    let reasons = contract_reasons();
    assert_eq!(reasons.len(), 3, "{reasons:#?}");
    for reason in &reasons {
        assert!(warning.message.contains(reason.as_str()), "the warning gives the contract's reason {reason:?}: {}", warning.message);
    }
    assert!(warning.hint.as_deref().is_some_and(|hint| hint.contains("still held while the program runs")), "{:?}", warning.hint);
    // On the `@budget` line.
    let line = PROGRAM[..warning.span.start].lines().count();
    assert_eq!(PROGRAM.lines().nth(line - 1).map(str::trim), Some("public @budget($0.05)"), "{:?}", warning.span);
}

/// The editor is shown the same warning.
#[test]
fn the_editor_is_shown_an_unchecked_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir);
    let analyzed = analyze_with_open_sources(PROGRAM, &path, None, &|_| None);
    assert!(analyzed.warnings.iter().any(|warning| warning.code == "W0252" && warning.message.contains("agent `loose`")), "{:#?}", analyzed.warnings);
}
