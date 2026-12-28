//! A run's result that holds a database handle prints the same on the
//! interpreter and in native code: the handle in its one recorded form
//! (`DbHandleInner::recorded`), a marker naming it that can never be read
//! back into a handle. `corvid build` refused such a result before, so
//! `corvid run` ran the program on the interpreter.

use std::path::Path;
use std::process::{Command, Output};

const RESULT: &str = r#"import "std:db" use db_open

agent main() -> Result<DbHandle, String>:
    return db_open("notes.sqlite")
"#;

const RECORD: &str = r#"import "std:db" use db_open

type Held:
    name: String
    db: DbHandle

agent main() -> Result<Held, String>:
    db = db_open("notes.sqlite")?
    return Ok(Held("notes", db))
"#;

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn run(dir: &Path, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "main.cor", "--target", target]).current_dir(dir).output().unwrap()
}

/// Runs `source` on both engines in one project, and answers what each
/// printed.
fn printed_by_both(source: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "[io]\nroot = \".\"\n").unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let interpreted = run(dir.path(), "interp");
    assert!(interpreted.status.success(), "{}", text(&interpreted));
    let native = run(dir.path(), "native");
    assert!(native.status.success(), "native code prints a result holding a handle: {}", text(&native));
    (String::from_utf8_lossy(&interpreted.stdout).trim().to_string(), String::from_utf8_lossy(&native.stdout).trim().to_string())
}

#[test]
fn a_result_holding_a_handle_prints_alike_on_both_engines() {
    let (interpreted, native) = printed_by_both(RESULT);
    assert!(interpreted.contains("\"tag\":\"db_handle_opaque_sentinel\""), "{interpreted}");
    assert!(interpreted.contains("notes.sqlite"), "{interpreted}");
    assert_eq!(native, interpreted);
}

#[test]
fn a_record_holding_a_handle_prints_alike_on_both_engines() {
    let (interpreted, native) = printed_by_both(RECORD);
    assert!(interpreted.contains("\"db\":{\"handle_id\":0"), "{interpreted}");
    assert_eq!(native, interpreted);
}
