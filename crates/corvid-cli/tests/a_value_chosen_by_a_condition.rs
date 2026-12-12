//! A value chosen by a condition: `a if condition else b`
//! (`docs/proposals/a-value-chosen-by-a-condition.md`;
//! `docs/launch/breadth-test.md`, finding 6).
//!
//! These tests run `corvid` on small programs and hold that the form
//! gives the side its condition picks, runs only that side, chains
//! through `else`, sits inside larger expressions, and is refused with a
//! plain message when it is written wrongly. One test runs the same
//! program compiled, and the two tiers must print the same.

use std::path::Path;
use std::process::{Command, Output};

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"shelf\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), source).unwrap();
    dir
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// What the program prints on the interpreter.
fn printed(source: &str) -> String {
    let dir = project(source);
    let interpreted = corvid(dir.path(), &["run", "--target", "interp"]);
    assert!(interpreted.status.success(), "interpreter: {}", said(&interpreted));
    String::from_utf8_lossy(&interpreted.stdout).to_string()
}

fn refused(source: &str) -> String {
    let dir = project(source);
    let checked = corvid(dir.path(), &["check"]);
    assert!(!checked.status.success(), "the program was accepted: {}", said(&checked));
    said(&checked)
}

#[test]
fn the_condition_picks_the_value() {
    let out = printed(
        "calc state(finished: Bool) -> String:\n    return \"finished\" if finished else \"to read\"\n\nagent main() -> String:\n    return state(true) + \", \" + state(false)\n",
    );
    assert!(out.contains("finished, to read"), "{out}");
}

#[test]
fn only_the_chosen_side_runs() {
    // Dividing by zero stops a program, so the side not chosen must not run.
    let out = printed(
        "calc share(total: Int, people: Int) -> Int:\n    return 0 if people == 0 else total / people\n\nagent main() -> String:\n    return share(100, 0).to_string() + \" and \" + share(100, 4).to_string()\n",
    );
    assert!(out.contains("0 and 25"), "{out}");
}

#[test]
fn compiled_code_gives_the_same_values_and_runs_only_the_chosen_side() {
    let source = "calc state(finished: Bool) -> String:
    return \"finished\" if finished else \"to read\"

calc share(total: Int, people: Int) -> Int:
    return 0 if people == 0 else total / people

agent main() -> String:
    return state(true) + \", \" + state(false) + \"; \" + share(100, 0).to_string() + \" and \" + share(100, 4).to_string()
";
    let interpreted = printed(source);
    let dir = project(source);
    let compiled = corvid(dir.path(), &["run", "--target", "native"]);
    assert!(compiled.status.success(), "compiled: {}", said(&compiled));
    let compiled = String::from_utf8_lossy(&compiled.stdout).to_string();
    assert!(compiled.contains("finished, to read; 0 and 25"), "{compiled}");
    assert_eq!(interpreted.trim(), compiled.trim(), "the two tiers disagree");
}

#[test]
fn else_chains_and_the_form_sits_inside_larger_expressions() {
    let out = printed(
        "calc size(n: Int) -> String:\n    return \"small\" if n < 10 else \"medium\" if n < 100 else \"large\"\n\nagent main() -> String:\n    count = 3\n    label = count.to_string() + (\" book\" if count == 1 else \" books\")\n    sizes = [size(5), size(50), size(500)]\n    return label + \": \" + sizes[0] + \", \" + sizes[1] + \", \" + sizes[2]\n",
    );
    assert!(out.contains("3 books: small, medium, large"), "{out}");
}

/// A `match` written as a block ends with its arms. The `if` on the next
/// line is a statement, not a condition choosing the match's value.
#[test]
fn an_if_statement_after_a_block_match_is_still_a_statement() {
    let out = printed(
        "agent main() -> String:\n    found: Option<Int> = Some(3)\n    known = match found:\n        Some(n) -> true\n        None -> false\n    if known:\n        return \"known\"\n    return \"unknown\"\n",
    );
    assert!(out.contains("known") && !out.contains("unknown"), "{out}");
}

#[test]
fn a_missing_else_and_two_types_are_refused_in_plain_words() {
    let missing = refused("agent main() -> String:\n    done = true\n    return \"finished\" if done\n");
    assert!(missing.contains("`else` and the value for when the condition is false: `a if condition else b`"), "{missing}");

    let two_types = refused("agent main() -> String:\n    done = true\n    return \"finished\" if done else 0\n");
    assert!(two_types.contains("String") && two_types.contains("Int"), "{two_types}");

    let not_a_condition = refused("agent main() -> String:\n    count = 3\n    return \"some\" if count else \"none\"\n");
    assert!(not_a_condition.contains("Bool"), "{not_a_condition}");
}
