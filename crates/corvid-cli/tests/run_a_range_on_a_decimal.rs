//! `corvid run` holds a `Decimal` to its range on the interpreter, and
//! says that it is running there, until native code checks the rule
//! (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 1).
//!
//! `corvid run` builds a native program when it can. Native code refuses
//! to build a rule it does not check, so without the step this test holds
//! the run would stop on that refusal, whose last words are "run it with
//! `corvid run`". This test goes when native code checks the rule: the
//! program then runs natively, and a test on both engines replaces it.

use std::process::Command;

const PROGRAM: &str = r#"type Invoice:
    amount: Decimal where between(0.01, 100000)

fn amount_of(text: String) -> Decimal:
    return match text.parse_decimal():
        Ok(amount) -> amount
        Err(why) -> -1

agent main(text: String) -> String:
    return "kept " + Invoice(amount_of(text)).amount.to_string()
"#;

fn run(amount: &str) -> (bool, String, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "main.cor", amount]).current_dir(dir.path()).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn corvid_run_holds_the_range_on_the_interpreter_and_says_where_it_runs() {
    let (ok, stdout, stderr) = run("100000.00");
    assert!(ok, "{stdout}\n{stderr}");
    assert!(stdout.contains("kept 100000.00"), "{stdout}\n{stderr}");
    assert!(stderr.contains("running via interpreter: native code does not check the rule `between(0.01, 100000)` on a `Decimal` yet"), "{stderr}");

    let (ok, stdout, stderr) = run("100000.01");
    assert!(!ok, "an amount past the bound stops the run: {stdout}\n{stderr}");
    assert!(stderr.contains("`Invoice.amount` must be between(0.01, 100000), but this value is 100000.01"), "{stderr}");
    assert!(!stderr.contains("native codegen does not yet support"), "{stderr}");
}
