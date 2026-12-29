//! An imported type runs its own module's rule. Lowering kept a calc
//! rule's definition as the module numbered it, so the merged program
//! looked up a different definition: the interpreter ran whatever calc of
//! the root file shared that number, or said the rule was not compiled,
//! and a built program did not compile (readiness 760).

use std::path::Path;
use std::process::{Command, Output};

fn run(dir: &Path, file: &str, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", &format!("src/{file}.cor"), "--target", target])
        .current_dir(dir)
        .output()
        .unwrap()
}

/// What a person reads: exit status and standard error, without the line
/// `corvid run` adds when it builds a native program.
fn said(output: &Output) -> (Option<i32>, String) {
    let err = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = err.lines().filter(|line| !line.starts_with('↻')).collect();
    (output.status.code(), lines.join("\n"))
}

/// The module that declares a type and its rule, with the rule's calc
/// declared after the agent that builds the record, so its id in the
/// module is one the root file's own calcs also use.
const CODES: &str = r#"public type Code:
    sku: String where valid_sku

agent text(t: String) -> String:
    return t

public agent make() -> String:
    c = Code(text("nope"))
    return c.sku

calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-")
"#;

/// An imported type runs its own module's rule, never a calc of the root
/// file that happens to share its id there. Before the fix, the
/// interpreter ran the root file's `accepts...` and kept "nope", and a
/// built program would not compile.
#[test]
fn an_imported_type_runs_its_own_rule_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"codes\"\nversion = \"0.1.0\"\n").unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("codes.cor"), CODES).unwrap();
    let accepting: String = (0..8).map(|i| format!("calc accepts{i}(s: String) -> Bool:\n    return true\n\n")).collect();
    std::fs::write(src.join("main.cor"), format!("import \"./codes\" use make\n\n{accepting}agent main() -> String:\n    return make()\n")).unwrap();
    let interpreted = said(&run(dir.path(), "main", "interp"));
    assert_eq!(interpreted.0, Some(1), "the interpreter runs `valid_sku`: {}", interpreted.1);
    assert!(interpreted.1.starts_with("error: `Code.sku` must satisfy `valid_sku`"), "the interpreter runs `valid_sku`: {}", interpreted.1);
    assert!(interpreted.1.contains("--> src/codes.cor:8:9"), "{}", interpreted.1);
    let built = said(&run(dir.path(), "main", "native"));
    assert_eq!(built, interpreted, "a built program runs the same rule");
}
