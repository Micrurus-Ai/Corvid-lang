//! One program on the interpreter and as a built binary, for a test that
//! holds both engines to the same answer or the same sentence for a stop.

#![allow(dead_code)]

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

/// `source` built as native code and run: its output, or what it stopped
/// with. A run that finishes frees what it made.
///
/// It is built as `corvid run --target native` builds it, with no check of
/// its tables at start, as the interpreter's half runs with none: these
/// tests hold the two engines to the same operation, on a database each
/// test makes as it needs. A program `corvid build` makes checks its tables
/// first (`corvid-cli`'s `a_built_program_checks_its_tables_before_it_starts`).
pub fn built(source: &str) -> Result<String, String> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).expect("write the program");
    let ir = compile_to_ir_with_config_at_path(source, &path, None).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let binary = corvid_codegen_cl::build_native_to_disk_with(&ir, "main", &path.with_file_name("main"), &[], corvid_codegen_cl::BuiltFor::default()).expect("builds");
    let output = std::process::Command::new(binary).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(stderr);
    }
    let count = |name: &str| -> i64 {
        stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
    };
    assert_eq!(count("ALLOCS"), count("RELEASES"), "a built run frees what it made: {stderr}");
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// What `main` of `source` answers on the interpreter, or the error it
/// stopped with.
pub async fn interpreted(source: &str) -> Result<String, String> {
    let ir = compile_to_ir(source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    match run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await {
        Ok(Value::String(answer)) => Ok(answer.to_string()),
        Ok(other) => panic!("expected text, got {other:?}"),
        Err(error) => Err(error.to_string()),
    }
}

/// `source` on both engines: the same answer from each, or a stop on each.
/// A stop answers the interpreter's error and the binary's error stream
/// together, so a sentence a test looks for must be in both.
pub async fn both_engines(source: &str) -> Result<String, String> {
    match (interpreted(source).await, built(source)) {
        (Ok(interpreted), Ok(built)) => {
            assert_eq!(built, interpreted, "the built binary answers as the interpreter does");
            Ok(interpreted)
        }
        (Err(interpreted), Err(built)) => Err(format!("{interpreted}\n--- built ---\n{built}")),
        (interpreted, built) => panic!("the engines disagree: interpreter {interpreted:?}, built {built:?}"),
    }
}

/// `sentence` is in both engines' words for a stop.
#[track_caller]
pub fn stopped_with(stop: &str, sentence: &str) {
    let (interpreted, built) = stop.split_once("\n--- built ---\n").expect("a stop from both engines");
    assert!(interpreted.contains(sentence), "the interpreter: {interpreted}\nexpected: {sentence}");
    assert!(built.contains(&format!("corvid: runtime error: {sentence}")) || built.contains(sentence), "the built binary: {built}\nexpected: {sentence}");
}
