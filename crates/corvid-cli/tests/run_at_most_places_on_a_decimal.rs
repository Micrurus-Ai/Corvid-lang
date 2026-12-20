//! `corvid run` holds a `Decimal` to its places on the interpreter, and
//! says that it is running there, until native code checks the rule
//! (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 2).
//!
//! `corvid run` builds a native program when it can. Native code refuses
//! to build a rule it does not check, so without the step this test holds
//! the run would stop on that refusal, whose last words are "run it with
//! `corvid run`". This test goes when native code checks the rule: the
//! program then runs natively, and the tests on both engines hold it.

use std::process::Command;

const PROGRAM: &str = r#"type Invoice:
    amount: Decimal where between(0.01, 100000) and at_most_places(2)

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
fn corvid_run_holds_the_places_on_the_interpreter_and_says_where_it_runs() {
    let (ok, stdout, stderr) = run("1.50");
    assert!(ok, "{stdout}\n{stderr}");
    assert!(stdout.contains("kept 1.50"), "{stdout}\n{stderr}");
    assert!(
        stderr.contains("running via interpreter: native code does not check the rule `between(0.01, 100000) and at_most_places(2)` on a `Decimal` yet"),
        "{stderr}"
    );

    for refused in ["1.005", "1.500"] {
        let (ok, stdout, stderr) = run(refused);
        assert!(!ok, "an amount with three places stops the run: {stdout}\n{stderr}");
        assert!(stderr.contains(&format!("`Invoice.amount` must be between(0.01, 100000) and at_most_places(2), but this value is {refused}")), "{stderr}");
        assert!(!stderr.contains("native codegen does not yet support"), "{stderr}");
    }
}

/// `corvid build` refuses the program by the rule's name, and never
/// builds one that would keep the amount unchecked.
#[test]
fn corvid_build_refuses_the_rule_by_name_until_native_code_checks_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor"]).current_dir(dir.path()).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "a program native code cannot check was built: {said}");
    assert!(said.contains("checking the rule `between(0.01, 100000) and at_most_places(2)` on a `Decimal`; run it with `corvid run`"), "{said}");
}
