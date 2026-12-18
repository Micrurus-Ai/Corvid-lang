//! `corvid test --only <text>` runs the tests whose names contain the
//! text. Found by a tester on 2026-12-16: the testing chapter had shown a
//! flag that did not exist, and there was no way to run one test.

use std::process::Command;

const PROGRAM: &str = r#"calc double(n: Int) -> Int:
    return n * 2

test doubles_a_small_number:
    assert double(2) == 4

test doubles_zero:
    assert double(0) == 0

test a_wrong_claim_about_three:
    assert double(3) == 7
"#;

fn corvid_test(args: &[&str]) -> (bool, String) {
    corvid_test_of(PROGRAM, args)
}

fn corvid_test_of(program: &str, args: &[&str]) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).arg("test").arg("main.cor").args(args).current_dir(dir.path()).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn only_runs_the_tests_whose_names_contain_the_text() {
    // The whole file fails, on its third test.
    let (ok, all) = corvid_test(&[]);
    assert!(!ok && all.contains("FAIL a_wrong_claim_about_three"), "{all}");

    // The two that match run, pass, and the run says what it left out.
    let (ok, some) = corvid_test(&["--only", "doubles"]);
    assert!(ok, "{some}");
    assert!(some.contains("PASS doubles_a_small_number") && some.contains("PASS doubles_zero"), "{some}");
    assert!(!some.contains("a_wrong_claim_about_three"), "{some}");
    assert!(some.contains("2 passed, 0 failed") && some.contains("ran 2 of 3 tests"), "{some}");

    // One test by its whole name.
    let (ok, one) = corvid_test(&["--only", "a_wrong_claim_about_three"]);
    assert!(!ok && one.contains("FAIL a_wrong_claim_about_three") && one.contains("ran 1 of 3 tests"), "{one}");
}

#[test]
fn a_text_no_test_has_fails_and_lists_the_tests() {
    let (ok, none) = corvid_test(&["--only", "refund"]);
    assert!(!ok, "a run of no tests is not a pass: {none}");
    assert!(none.contains("no test's or eval's name contains `refund`"), "{none}");
    assert!(none.contains("doubles_a_small_number, doubles_zero, a_wrong_claim_about_three"), "{none}");
}

#[test]
fn the_help_says_how_to_run_some_tests_before_anything_else() {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["test", "--help"]).output().unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    let only = help.find("--only refund").expect("the help shows the flag in use");
    let older = help.find("dimensions").expect("the older targets are still listed");
    assert!(only < older, "{help}");
}

/// Evals are chosen by name as tests are (readiness 194): those whose
/// name holds the text run, and the baseline is compared for those alone.
#[test]
fn only_runs_the_evals_it_names_against_their_baseline() {
    let program = format!("{PROGRAM}\neval doubling_holds:\n    assert double(4) == 8\n\neval halving_holds:\n    assert double(5) == 10\n");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), &program).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_corvid")).arg("test").arg("main.cor").args(args).current_dir(dir.path()).output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    // A text that only an eval holds runs that eval and no test.
    let (_, written) = run(&["--update-baseline"]);
    assert!(written.contains("baseline"), "{written}");
    let (ok, one) = run(&["--only", "doubling"]);
    assert!(ok, "{one}");
    assert!(one.contains("doubling_holds") && !one.contains("halving_holds"), "only the named eval runs: {one}");
    assert!(one.contains("ran 1 of 2 evals"), "{one}");
    assert!(!one.contains("removed"), "an eval not chosen is not counted as removed: {one}");

    // A chosen eval that scores lower than its baseline fails the run.
    let lowered = program.replace("assert double(4) == 8", "assert double(4) == 9");
    std::fs::write(dir.path().join("main.cor"), &lowered).unwrap();
    let (ok, worse) = run(&["--only", "doubling"]);
    assert!(!ok, "a chosen eval below its baseline fails: {worse}");

    // Writing a baseline from some of the evals is refused outright.
    let (ok, refused) = run(&["--only", "doubling", "--update-baseline"]);
    assert!(!ok && refused.contains("--update-baseline") && refused.contains("cannot be used with"), "{refused}");
}
