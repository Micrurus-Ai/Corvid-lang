//! Exact money XM-1: the IR carries every amount as the source writes it,
//! so the checker, the contract and the interpreter hold an agent to the
//! same amount, to the last digit, even one a float cannot hold.

use corvid_driver::{compile_to_application_contract_with_config, compile_to_ir, run_ir_with_runtime};
use std::sync::Arc;

/// Twenty significant digits: more than an `f64` holds, so a float in the
/// IR would round each of these to a neighbour.
const COSTS: &str = "effect quick:\n    cost: $0.10000000000000000001\n\n\
                     effect slow:\n    cost: $0.20000000000000000002\n\n\
                     tool look_up(q: String) -> String uses quick\n\n\
                     prompt first(t: String) -> String uses quick:\n    \"First {t}\"\n\n\
                     prompt second(t: String) -> String uses slow:\n    \"Second {t}\"\n\n";

fn program(budget: &str) -> String {
    format!(
        "{COSTS}public @budget(${budget})\nagent main() -> String:\n    found = first(\"a\")\n    return second(found)\n\n\
         public agent find(q: String) -> String:\n    return look_up(q)\n"
    )
}

fn amount(text: &str) -> corvid_decimal::Decimal {
    corvid_decimal::Decimal::parse(text).unwrap()
}

#[test]
fn the_ir_carries_each_amount_as_written() {
    let ir = compile_to_ir(&program("0.30000000000000000003")).unwrap_or_else(|d| panic!("{d:#?}"));
    let prompt = |name: &str| ir.prompts.iter().find(|p| p.name == name).unwrap().effect_cost;
    assert_eq!(prompt("first"), amount("0.10000000000000000001"));
    assert_eq!(prompt("second"), amount("0.20000000000000000002"));
    assert_eq!(ir.tools.iter().find(|t| t.name == "look_up").unwrap().effect_cost, amount("0.10000000000000000001"));
    assert_eq!(ir.agents.iter().find(|a| a.name == "main").unwrap().cost_budget, Some(amount("0.30000000000000000003")));
}

/// Spending exactly the budget is within it, at run time as at compile
/// time; one unit in the twentieth place over is refused when the program
/// is checked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_budget_spent_to_the_last_digit_runs_and_one_digit_over_does_not_compile() {
    let ir = compile_to_ir(&program("0.30000000000000000003")).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder()
        .llm(Arc::new(corvid_runtime::MockAdapter::new("mock").reply("first", serde_json::json!("one")).reply("second", serde_json::json!("two"))))
        .default_model("mock")
        .build();
    let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("exactly the budget runs");
    assert_eq!(answer, corvid_vm::Value::String("two".into()));

    let over = compile_to_ir(&program("0.30000000000000000002")).expect_err("one unit over");
    assert!(over.iter().any(|d| d.message.contains("0.30000000000000000003")), "{over:#?}");
}

/// The contract and the IR give the same amount, as the same text: the
/// budget the contract publishes is the IR's, and a tool-only agent's
/// bound is the tool's declared cost the IR carries.
#[test]
fn the_contract_and_the_ir_give_the_same_amount() {
    let source = program("0.30000000000000000003");
    let ir = compile_to_ir(&source).unwrap_or_else(|d| panic!("{d:#?}"));
    let contract = compile_to_application_contract_with_config(&source, "app.cor", "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let capabilities = |name: &str| serde_json::to_value(&contract.agents.iter().find(|a| a.name == name).unwrap().capabilities).unwrap();
    let budget = ir.agents.iter().find(|a| a.name == "main").unwrap().cost_budget.unwrap();
    assert_eq!(capabilities("main")["budget_usd"], serde_json::json!(budget.to_string()));
    let tool = ir.tools.iter().find(|t| t.name == "look_up").unwrap().effect_cost;
    assert_eq!(capabilities("find")["cost"]["bound_usd"], serde_json::json!(tool.to_string()));
}
