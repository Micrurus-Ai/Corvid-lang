//! A program's agent calls nest at most 10,000 deep, counted, on both
//! engines (readiness item 397). A recursion that never reaches its base
//! case stops with the same sentence on the interpreter and as a built
//! binary, before it uses up the machine's stack, and a recursion exactly
//! 10,000 calls deep still answers on both. Before, a built binary had no
//! limit and died of a stack overflow.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"agent down(n: Int) -> Int:
    if n == 0:
        return 0
    return down(n - 1) + 1

agent main(n: Int) -> Int:
    return down(n)
"#;

const SENTENCE: &str =
    "calls nested more than 10000 deep, so the run stopped; a recursion that never reaches its base case does this";

fn run(source: &Path, target: &str, n: i64) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "--target", target])
        .arg(source)
        .arg(n.to_string())
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn an_endless_recursion_stops_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("deep.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    for target in ["interpreter", "native"] {
        // `main` calls `down` 10,000 times nested, `down(9999)` to `down(0)`.
        let deepest = run(&source, target, 9_999);
        assert!(deepest.status.success(), "{target}: 10,000 nested calls answer: {}", said(&deepest));
        assert_eq!(String::from_utf8_lossy(&deepest.stdout).trim(), "9999", "{target}: {}", said(&deepest));

        // One more is past the limit.
        let past = run(&source, target, 10_000);
        assert!(!past.status.success(), "{target}: 10,001 nested calls stop: {}", said(&past));
        assert!(said(&past).contains(SENTENCE), "{target} says why it stopped: {}", said(&past));
        assert_eq!(past.status.code(), Some(1), "{target} stops as a runtime error, not a crash: {}", said(&past));

        // A recursion with no base case stops the same way.
        let endless = run(&source, target, -1);
        assert!(said(&endless).contains(SENTENCE), "{target}: {}", said(&endless));
        assert_eq!(endless.status.code(), Some(1), "{target}: {}", said(&endless));
    }
}
