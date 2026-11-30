//! `@budget` at run time in native code (native parallel arms NP-4a). A
//! compiled binary stops the moment a spend passes a budget, with the
//! interpreter's own message, and a budget covers everything its call tree
//! spends, arms included.
//!
//! The binary's model is the test mock, priced through the test-only
//! `CORVID_TEST_MOCK_LLM_PRICE` and `CORVID_TEST_MOCK_LLM_TOKENS`: every
//! call reports one token in and one out at $0.15 each, $0.30 a call.

use super::{ir_of, native_command, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;

const PROMPT: &str = "prompt answer(q: String) -> String:\n    \"Answer {q}.\"\n\n";

fn run_priced(src: &str) -> std::process::Output {
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    native_command(&bin)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
        .env("CORVID_MODEL", "priced")
        .env("CORVID_TEST_MOCK_LLM_PRICE", "0.15,0.15")
        .env("CORVID_TEST_MOCK_LLM_TOKENS", "1,1")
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
