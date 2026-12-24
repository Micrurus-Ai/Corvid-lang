//! A loop over a range counts without building a list, so a range no list
//! holds now runs instead of being refused. A budget still stops it: an
//! agent with `@budget` whose loop calls a model stops at the call that
//! passes the budget, with the same sentence, on the interpreter and built.
//! So "runs instead of refused" never becomes "runs on unnoticed".
//!
//! The model is the test mock, priced by the program's own `model`
//! declaration: each call reports a thousand tokens in and a thousand out,
//! at $150 a million each way, so $0.30 a call, and the second call passes
//! the $0.50 budget.

use std::process::{Command, Stdio};

const PROGRAM: &str = r#"model priced:
    input_cost_per_million: $150
    output_cost_per_million: $150

prompt answer(q: String) -> String:
    "Answer {q}."

@budget($0.50)
agent main() -> String:
    last = ""
    for n in range(0, 1000000000000000000):
        last = answer("again")
    return last
"#;

#[test]
fn a_counted_loop_over_a_huge_range_stops_at_its_budget_on_both_tiers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let sentence = corvid_runtime::budget::budget_exceeded_message(0.50, 0.60);
    for target in ["interpreter", "native"] {
        let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .args(["run", "--target", target, "main.cor"])
            .current_dir(dir.path())
            .stdin(Stdio::null())
            .env_remove("CORVID_CONFIG")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_RESPONSE", "an answer")
            .env("CORVID_MODEL", "priced")
            .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,1000")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "the budget stops the {target} run: {stderr}");
        assert!(stderr.contains(&sentence), "the {target} run says `{sentence}`: {stderr}");
    }
}
