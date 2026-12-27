//! A name given a value of another type inside an `if` or a loop is
//! refused by `corvid check` and by `corvid build` alike, with the same
//! error, and a program that keeps one type checks and builds. Before, the
//! checker passed the program and the interpreter returned the earlier
//! value, an `Int` from an agent declared to return a `String`, while a
//! build stopped on its own words.

use std::path::Path;
use std::process::{Command, Output};

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .expect("run corvid")
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), source).expect("write");
    dir
}

/// The error line a run prints for the refusal: `[E0271] error: ...`.
fn refusal_line(text: &str) -> String {
    text.lines()
        .find(|line| line.contains("[E0271]"))
        .unwrap_or_else(|| panic!("the refusal is E0271:\n{text}"))
        .trim()
        .to_string()
}

fn check_and_build_refuse_alike(source: &str, expected: &str) {
    let dir = project(source);
    let checked = corvid(dir.path(), &["check", "main.cor"]);
    let built = corvid(dir.path(), &["build", "main.cor"]);
    assert!(!checked.status.success(), "check refuses it: {}", said(&checked));
    assert!(!built.status.success(), "build refuses it: {}", said(&built));
    let from_check = refusal_line(&said(&checked));
    assert!(from_check.contains(expected), "the error says what holds what: {from_check}");
    assert_eq!(from_check, refusal_line(&said(&built)), "check and build say the same");
}

#[test]
fn a_name_given_another_type_inside_an_if_is_refused_by_check_and_build() {
    check_and_build_refuse_alike(
        "agent pick(flag: Bool) -> String:\n    word = 1\n    if flag:\n        word = \"a\" + \"b\"\n    return word\n\nagent main() -> String:\n    return pick(false)\n",
        "`word` holds `Int`, and inside this `if` it would hold `String`",
    );
}

#[test]
fn a_name_given_another_type_inside_a_loop_is_refused_by_check_and_build() {
    check_and_build_refuse_alike(
        "agent count(items: List<String>) -> Int:\n    word = 1\n    total = 0\n    for item in items:\n        total = total + word\n        word = item\n    return total\n\nagent main() -> Int:\n    return count([\"a\", \"b\"])\n",
        "`word` holds `Int`, and inside this `for` loop it would hold `String`",
    );
}

/// A new name inside the branch is the fix the error gives, and the
/// program checks and builds.
#[test]
fn a_new_name_inside_the_branch_checks_and_builds() {
    let dir = project(
        "agent pick(flag: Bool) -> String:\n    word = 1\n    if flag:\n        text = \"a\" + \"b\"\n        return text\n    return \"none\"\n\nagent main() -> String:\n    return pick(false)\n",
    );
    let checked = corvid(dir.path(), &["check", "main.cor"]);
    assert!(checked.status.success(), "check passes it: {}", said(&checked));
    let built = corvid(dir.path(), &["build", "main.cor"]);
    assert!(built.status.success(), "build builds it: {}", said(&built));
}
