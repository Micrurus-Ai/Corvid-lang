//! `@budget` at run time: the actual spend of an agent's whole call tree is
//! held to its budget, as the compile-time check holds its worst case.
//!
//! Every prompt call here costs $0.30: two tokens at $0.15 each.

use super::*;

fn runtime() -> Runtime {
    Runtime::builder()
        .llm(Arc::new(MockAdapter::new("priced").reply_with_usage(
            "answer",
            json!("an answer"),
            TokenUsage { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2, cache_read_tokens: 0, cache_write_tokens: 0 },
        )))
        .model(RegisteredModel::new("priced").cost_per_token_in(0.15).cost_per_token_out(0.15))
        .default_model("priced")
        .build()
}

fn budget_failure(src: &str) -> (f64, f64) {
    let ir = ir_of(src);
    let rt = runtime();
    let err = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { run_agent(&ir, "main", vec![], &rt).await })
        .expect_err("the budget stops the run");
    match err.kind {
        InterpErrorKind::BudgetExceeded { budget, used } => (budget, used),
        other => panic!("expected BudgetExceeded, got {other:?}"),
    }
}

const PROMPT: &str = "prompt answer(q: String) -> String:\n    \"Answer {q}.\"\n\n";

/// A budgeted agent's budget covers what the agents it calls spend: a
/// helper's two calls, $0.60, pass a $0.50 budget, whether or not the
/// helper has a budget of its own.
#[test]
fn spend_through_a_helper_counts_toward_the_callers_budget() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    first = answer(\"one\")\n    return answer(\"two\")\n\n\
         @budget($0.50)\nagent main() -> String:\n    return helper()\n"
    );
    let (budget, used) = budget_failure(&src);
    assert_eq!((budget, used), (0.50, 0.60), "exactly, with no float error");
}

/// The caller's spend before the call and the helper's spend add up.
#[test]
fn a_callers_and_its_helpers_spend_add_up() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    return answer(\"two\")\n\n\
         @budget($0.80)\nagent main() -> String:\n    first = answer(\"one\")\n    second = helper()\n    return answer(\"three\")\n"
    );
    let (budget, used) = budget_failure(&src);
    assert_eq!((budget, used), (0.80, 0.90), "exactly, with no float error");
}

/// A helper with a budget of its own is held to it, inside a caller whose
/// budget is larger.
#[test]
fn a_helpers_own_budget_still_holds() {
    let src = format!(
        "{PROMPT}@budget($0.50)\nagent helper() -> String:\n    first = answer(\"one\")\n    return answer(\"two\")\n\n\
         @budget($5.00)\nagent main() -> String:\n    return helper()\n"
    );
    let (budget, used) = budget_failure(&src);
    assert_eq!((budget, used), (0.50, 0.60), "exactly, with no float error");
}

/// A budget is spent to the cent (exact money EM-1): three calls of $0.10
/// fit a $0.30 budget exactly. Added as floats they are
/// 0.30000000000000004, past the budget, and the run used to stop at the
/// third call though it was within budget.
#[test]
fn a_budget_is_spent_exactly_to_the_cent() {
    let src = format!(
        "{PROMPT}@budget($0.30)\nagent main() -> String:\n    first = answer(\"one\")\n    second = answer(\"two\")\n    return answer(\"three\")\n"
    );
    let ir = ir_of(&src);
    let rt = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("priced").reply_with_usage(
            "answer",
            json!("an answer"),
            TokenUsage { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2, cache_read_tokens: 0, cache_write_tokens: 0 },
        )))
        .model(RegisteredModel::new("priced").cost_per_token_in(0.05).cost_per_token_out(0.05))
        .default_model("priced")
        .build();
    assert_ne!(0.1_f64 + 0.1 + 0.1, 0.3, "the float sum this replaces is past the budget");
    let out = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { run_agent(&ir, "main", vec![], &rt).await });
    assert!(out.is_ok(), "three $0.10 calls fit $0.30 exactly: {out:?}");
}

/// Within budget, a call tree runs to its answer.
#[test]
fn a_call_tree_within_its_budget_runs() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    return answer(\"two\")\n\n\
         @budget($0.60)\nagent main() -> String:\n    first = answer(\"one\")\n    return helper()\n"
    );
    let ir = ir_of(&src);
    let rt = runtime();
    let out = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { run_agent(&ir, "main", vec![], &rt).await });
    assert!(out.is_ok(), "{out:?}");
}

/// The program's own `model` declaration prices its calls (model prices
/// MP-1): with no price given to the runtime, the declared $150,000 a
/// million each way makes each one-token-each-way call cost $0.30, and the
/// budget stops the run at the same point.
#[test]
fn a_declared_price_prices_the_call_a_budget_is_held_to() {
    let src = format!(
        "model priced:\n    input_cost_per_million: $150000\n    output_cost_per_million: $150000\n\n\
         {PROMPT}agent helper() -> String:\n    first = answer(\"one\")\n    return answer(\"two\")\n\n\
         @budget($0.50)\nagent main() -> String:\n    return helper()\n"
    );
    let ir = ir_of(&src);
    let rt = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("priced").reply_with_usage(
            "answer",
            json!("an answer"),
            TokenUsage { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2, cache_read_tokens: 0, cache_write_tokens: 0 },
        )))
        .default_model("priced")
        .build();
    let err = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { run_agent(&ir, "main", vec![], &rt).await })
        .expect_err("the declared price makes the budget stop the run");
    match err.kind {
        InterpErrorKind::BudgetExceeded { budget, used } => {
            assert_eq!((budget, used), (0.50, 0.60), "exactly, with no float error");
        }
        other => panic!("expected BudgetExceeded, got {other:?}"),
    }
}

/// Under a budget, a call to a billed provider's model with no price is
/// refused before it is sent (model prices MP-2): the default model here is
/// OpenAI's, with no price anywhere, and nothing reaches the provider.
#[test]
fn a_budgeted_call_to_an_unpriced_billed_model_is_refused_before_it_is_sent() {
    let src = format!("{PROMPT}@budget($0.50)\nagent main() -> String:\n    return answer(\"one\")\n");
    let ir = ir_of(&src);
    let rt = Runtime::builder()
        .llm(Arc::new(corvid_runtime::llm::openai::OpenAiAdapter::new("not-a-key")))
        .default_model("gpt-4o-mini")
        .build();
    let err = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { run_agent(&ir, "main", vec![], &rt).await })
        .expect_err("the unpriced call is refused");
    match err.kind {
        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::UnpricedModelUnderBudget { model, .. }) => {
            assert_eq!(model, "gpt-4o-mini");
        }
        other => panic!("expected the unpriced call refused, got {other:?}"),
    }
}

/// The model an `ensemble` asks when its members disagree is held to the
/// same rule as its members: unpriced and billed, it is never asked under a
/// budget.
#[test]
fn an_unpriced_model_asked_on_a_disagreement_is_refused_before_it_is_sent() {
    let model = |name: &str| format!("model {name}:\n    temperature: 0.1\n\n");
    let src = format!(
        "{}{}{}prompt voted() -> String:\n    ensemble [a, b] vote majority on disagreement escalate_to o3\n    \"Vote.\"\n\n\
         @budget($0.50)\nagent main() -> String:\n    return voted()\n",
        model("a"),
        model("b"),
        model("o3"),
    );
    let ir = ir_of(&src);
    let rt = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("a").reply("voted", json!("yes"))))
        .llm(Arc::new(MockAdapter::new("b").reply("voted", json!("no"))))
        .llm(Arc::new(corvid_runtime::llm::openai::OpenAiAdapter::new("not-a-key").with_base_url("http://127.0.0.1:9")))
        .build();
    let err = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { run_agent(&ir, "main", vec![], &rt).await })
        .expect_err("the unpriced call is refused");
    match err.kind {
        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::UnpricedModelUnderBudget { model, .. }) => assert_eq!(model, "o3"),
        other => panic!("expected the unpriced call refused, got {other:?}"),
    }
}
