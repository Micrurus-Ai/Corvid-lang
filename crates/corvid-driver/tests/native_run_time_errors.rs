//! A compiled program's arithmetic failure says what failed and on which
//! line (market readiness, item 13). It printed "integer overflow,
//! division by zero, or index out of bounds" for every cause, with no
//! line, where the interpreter names the cause and points at the line.

use std::process::Command;

use corvid_driver::{build_or_get_cached_native, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

// The failing operations are on lines 5, 7, 9 and 10.
const PROGRAM: &str = "agent main(which: Int) -> Int:
    big = 9223372036854775807
    zero = which - which
    if which == 1:
        return big + which
    if which == 2:
        return 10 / zero
    if which == 3:
        return 10 % zero
    return (0 - big - 1) / (zero - 1)
";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compiled_program_names_the_cause_and_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("the program compiles");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native(&source, PROGRAM, &ir, None).expect("native build").path;
    for (which, cause, line) in [(1, "integer overflow", 5), (2, "division by zero", 7), (3, "modulo by zero", 9), (4, "integer overflow", 10)] {
        let output = Command::new(&binary).arg(which.to_string()).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "case {which} must stop: {}", String::from_utf8_lossy(&output.stdout));
        assert!(
            stderr.lines().any(|shown| shown == format!("corvid: runtime error: {cause}, at line {line}")),
            "case {which}: expected `{cause}, at line {line}` in:\n{stderr}"
        );
        // The interpreter gives the same cause for the same input.
        let error = run_ir_with_runtime(&ir, None, vec![Value::Int(which)], &Runtime::builder().build()).await.expect_err("the interpreter stops too");
        assert!(error.to_string().contains(cause), "case {which}: interpreter said `{error}`, native said `{cause}`");
    }
}
