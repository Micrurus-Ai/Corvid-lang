//! `@budget` at run time in native code (native parallel arms NP-4a). A
//! compiled binary stops the moment a spend passes a budget, with the
//! interpreter's own message, and a budget covers everything its call tree
//! spends, arms included.
//!
//! The binary's model is the test mock, priced by the program's own `model`
//! declaration (model prices MP-1): every call reports a thousand tokens in
//! and a thousand out, at $150 a million each way, so $0.30 a call.

use super::{ir_of, native_command, test_tools_lib_path};
use super::build_native_to_disk;

const PROMPT: &str = "model priced:\n    input_cost_per_million: $150\n    output_cost_per_million: $150\n\n\
                      prompt answer(q: String) -> String:\n    \"Answer {q}.\"\n\n";

fn run_priced(src: &str) -> std::process::Output {
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    native_command(&bin)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
        .env("CORVID_MODEL", "priced")
        .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000")
        .output()
        .expect("run compiled binary")
}

fn assert_stopped_at(output: &std::process::Output, budget: f64, used: f64) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the budget should stop the binary; stderr={stderr}");
    let message = corvid_runtime::budget::budget_exceeded_message(budget, used);
    assert!(stderr.contains(&message), "expected `{message}`; stderr={stderr}");
}

/// A helper's two calls, $0.60, pass the caller's $0.50 budget: the binary
/// stops at the second call, as the interpreter does.
#[test]
fn a_helpers_spend_stops_a_compiled_caller_at_its_budget() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    first = answer(\"one\")\n    return answer(\"two\")\n\n\
         @budget($0.50)\nagent main() -> String:\n    return helper()\n"
    );
    assert_stopped_at(&run_priced(&src), 0.50, 0.60);
}

/// Inside a `parallel:` block, an arm's spend counts toward the budget
/// around the block.
#[test]
fn an_arms_spend_counts_toward_the_budget_around_its_block() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    first = answer(\"one\")\n    return answer(\"two\")\n\n\
         @budget($0.50)\nagent main() -> String:\n    parallel:\n        a = helper()\n        b = answer(\"three\")\n    return a + b\n"
    );
    let output = run_priced(&src);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the budget should stop the binary; stderr={stderr}");
    assert!(stderr.contains("budget exceeded") && stderr.contains("over budget $0.5000"), "stderr={stderr}");
}

/// Within its budget, a compiled call tree runs to its answer.
#[test]
fn a_compiled_call_tree_within_its_budget_runs() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    return answer(\"two\")\n\n\
         @budget($0.60)\nagent main() -> String:\n    first = answer(\"one\")\n    return helper()\n"
    );
    let output = run_priced(&src);
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "an answer");
}

/// A `corvid.toml` price overrides the declared one for a deployment: at
/// $50 a million each way a call costs $0.10, so the same two calls stay
/// within the $0.50 budget the declared price passes.
#[test]
fn a_configured_price_overrides_the_declared_one() {
    let src = format!(
        "{PROMPT}agent helper() -> String:\n    first = answer(\"one\")\n    return answer(\"two\")\n\n\
         @budget($0.50)\nagent main() -> String:\n    return helper()\n"
    );
    let ir = ir_of(&src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    std::fs::write(
        tmp.path().join("corvid.toml"),
        "[llm.models.priced]\ninput_cost_per_million = \"$50\"\noutput_cost_per_million = \"$50\"\n",
    )
    .unwrap();
    let output = native_command(&bin)
        .current_dir(tmp.path())
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
        .env("CORVID_MODEL", "priced")
        .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000")
        .output()
        .expect("run compiled binary");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
}

/// A compiled binary refuses a budgeted call to a billed provider's model
/// with no price before sending it (model prices MP-2), as the interpreter
/// does: `CORVID_MODEL` names an OpenAI model, priced nowhere, and the key
/// is not a real one, so a call that were sent would fail differently.
#[test]
fn a_compiled_budgeted_call_to_an_unpriced_billed_model_is_refused_before_it_is_sent() {
    let src = "prompt answer(q: String) -> String:\n    \"Answer {q}.\"\n\n@budget($0.50)\nagent main() -> String:\n    return answer(\"one\")\n";
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = native_command(&bin)
        .current_dir(tmp.path())
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env("CORVID_MODEL", "gpt-4o-mini")
        .env("OPENAI_API_KEY", "not-a-key")
        .output()
        .expect("run compiled binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the call should be refused; stderr={stderr}");
    assert!(
        stderr.contains("has no price") && stderr.contains("the call was not sent") && stderr.contains("input_cost_per_million"),
        "stderr={stderr}"
    );
}

/// Exact money XM-2: the binary holds a budget and a price to every digit
/// the source writes, past what a float holds. At $150.00000000000000005 a
/// million each way, a call costs $0.3000000000000000001. A budget of
/// exactly that runs; a budget one unit in the twentieth place under it
/// stops the binary. A float would read both budgets and the price as
/// $0.3 and $150, and let both run.
#[test]
fn a_compiled_budget_and_price_hold_to_the_last_digit() {
    let prompt = PROMPT.replace("$150", "$150.00000000000000005");
    let program = |budget: &str| format!("{prompt}@budget(${budget})\nagent main() -> String:\n    return answer(\"one\")\n");

    let exact = run_priced(&program("0.3000000000000000001"));
    assert!(exact.status.success(), "spent exactly: stderr={}", String::from_utf8_lossy(&exact.stderr));

    let under = run_priced(&program("0.30000000000000000009"));
    let stderr = String::from_utf8_lossy(&under.stderr);
    assert!(!under.status.success() && stderr.contains("budget exceeded"), "one unit over stops: stderr={stderr}");
}

/// A prompt on a model with no price is charged its declared cost, as the
/// interpreter charges it (exact money XM-2): each `parallel` arm that
/// calls it reports a spend of the declared $0.2, not $0.
#[test]
fn an_unpriced_calls_declared_cost_is_its_spend_in_a_compiled_binary() {
    let src = "effect pricey:\n    cost: $0.2\n\n\
               prompt answer(q: String) -> String uses pricey:\n    \"Answer {q}.\"\n\n\
               agent main() -> String:\n    parallel:\n        a = answer(\"one\")\n        b = answer(\"two\")\n    return a + b\n";
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let trace = tmp.path().join("trace.jsonl");
    let output = native_command(&bin)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
        .env("CORVID_MODEL", "plain")
        .env("CORVID_TRACE_PATH", &trace)
        .output()
        .expect("run compiled binary");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    let text = std::fs::read_to_string(&trace).expect("a trace");
    let spends: Vec<serde_json::Value> = text
        .lines()
        .filter(|line| line.contains("parallel.branch.finished"))
        .map(|line| {
            let event: serde_json::Value = serde_json::from_str(line).unwrap();
            event["payload"]["cost"].clone()
        })
        .collect();
    assert_eq!(spends, vec![serde_json::json!(0.2), serde_json::json!(0.2)], "trace:\n{text}");
}

/// A compiled fan-out is refused before any item starts when its worst
/// case no longer fits what is left of the budget (native parallel arms
/// NP-4). The program's worst case fits the budget when checked: five
/// items at a declared $0.10. At run time two model calls have spent
/// $0.60 of the $1.00 first, so the $0.50 the items could cost does not
/// fit the $0.40 left, and the binary stops with the interpreter's reason.
#[test]
fn a_compiled_fan_out_is_refused_before_it_starts_when_the_budget_left_cannot_cover_it() {
    let src = format!(
        "{PROMPT}effect pricey:\n    cost: $0.10\n\ntool slow_answer(ms: Int) -> Int uses pricey\n\n\
         @budget($1.00)\nagent main() -> Int:\n    first = answer(\"one\")\n    second = answer(\"two\")\n    \
         out = parallel for ms in [1, 1, 1, 1, 1], at most 2:\n        slow_answer(ms)\n    return out.length()\n"
    );
    let output = run_priced(&src);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the fan-out should be refused; stderr={stderr}");
    let reason = corvid_runtime::parallel_group::fan_out_over_budget_message(5, 0.10, 0.40);
    assert!(stderr.contains(&reason), "expected `{reason}`; stderr={stderr}");
}

/// The cost each arm of a `parallel:` block reports in the trace at `path`,
/// the least first.
fn arm_spends(path: &std::path::Path) -> Vec<f64> {
    let text = std::fs::read_to_string(path).expect("a trace");
    let mut spends: Vec<f64> = text
        .lines()
        .filter(|line| line.contains("parallel.branch.finished"))
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["payload"]["cost"].as_f64().unwrap())
        .collect();
    spends.sort_by(f64::total_cmp);
    spends
}

/// A `cacheable` prompt's saved answer costs nothing: no model is asked, so
/// the cost its prompt declares, which says what asking costs, is spent once
/// for a question asked twice, on both engines. The spend is read from the
/// trace: a budget cannot show it, since the compiler counts a declared cost
/// for every call.
#[test]
fn a_saved_answer_is_not_charged_the_cost_its_prompt_declares() {
    for (cacheable, spent) in [("false", 0.4), ("true", 0.2)] {
        let src = r#"effect pricey:
    cost: $0.2

prompt answer(q: String) -> String uses pricey:
    cacheable: CACHED
    "Answer {q}."

agent twice() -> String:
    first = answer("one")
    return first + answer("one")

agent once() -> String:
    return "none"

agent main() -> String:
    parallel:
        a = twice()
        b = once()
    return a + b
"#
        .replace("CACHED", cacheable);
        let ir = ir_of(&src);
        let tmp = tempfile::tempdir().expect("tempdir");
        let runtime = corvid_runtime::Runtime::builder()
            .llm(std::sync::Arc::new(corvid_runtime::MockAdapter::new("plain").reply("answer", serde_json::json!("an answer"))))
            .default_model("plain")
            .trace_to(tmp.path())
            .build();
        tokio::runtime::Runtime::new().unwrap().block_on(corvid_vm::run_agent(&ir, "main", vec![], &runtime)).expect("interpreter run");
        assert_eq!(arm_spends(runtime.tracer().path()), [0.0, spent], "interpreter, cacheable: {cacheable}");

        let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()]).expect("compile + link");
        let trace = tmp.path().join("native.jsonl");
        let output = native_command(&bin)
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
            .env("CORVID_MODEL", "plain")
            .env("CORVID_TRACE_PATH", &trace)
            .output()
            .expect("run compiled binary");
        assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(arm_spends(&trace), [0.0, spent], "native, cacheable: {cacheable}");
    }
}
