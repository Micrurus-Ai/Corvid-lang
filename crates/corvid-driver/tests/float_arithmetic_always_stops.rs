//! A `Float` operation whose answer is not a finite number stops the run
//! (`docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`). Where
//! the compiler can see that it always stops (everything in it written in
//! the program, or a divisor written as zero) it warns, `W0215`: a warning
//! and not an error, so a program that compiled still compiles. A constant
//! expression that calls a calc and reaches such an operation is warned of
//! the same way, where an older arithmetic fault there is the error
//! `E0269`. When run, the stop names the operation, its values and the
//! line, on the interpreter and in a built program.

use std::process::Command;

use corvid_driver::{analyze_with_config_at_path, build_or_get_cached_native, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;

/// What `corvid check` says of `source`: its errors and its warnings, each
/// with its code.
fn checked(source: &str) -> (Vec<String>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).unwrap();
    let result = analyze_with_config_at_path(source, &path, None);
    let show = |found: &[corvid_driver::Diagnostic]| found.iter().map(|d| format!("[{}] {}", d.code, d.message)).collect::<Vec<_>>();
    (show(&result.diagnostics), show(&result.warnings))
}

#[test]
fn constant_float_arithmetic_that_always_stops_is_a_warning() {
    for (body, reason) in [
        ("return 1.0 / 0.0", "division by zero: `1.0 / 0.0`"),
        ("return 1e308 * 10.0", "Float overflow: `1.0e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)"),
        ("return 5.5 % 0.0", "modulo by zero: `5.5 % 0.0`"),
        ("return 1 / 0.0", "division by zero: `1.0 / 0.0`"),
        ("return x / 0.0", "division by zero: the divisor is written as `0.0`"),
        ("return (x + 1.0) % 0.0", "modulo by zero: the divisor is written as `0.0`"),
    ] {
        let (errors, warnings) = checked(&format!("agent main(x: Float) -> Float:\n    {body}\n"));
        assert!(errors.is_empty(), "`{body}` still compiles: {errors:#?}");
        assert_eq!(warnings, [format!("[W0215] this arithmetic stops the run every time it is reached: {reason}")], "`{body}`");
    }
}

#[test]
fn float_arithmetic_that_can_succeed_is_left_alone() {
    for body in ["return x / 2.0", "return 1.0 / 3.0", "return x / x", "return -1e308 * 1.0", "return 1e-200 * 1e-200", "return 0.0 * -7.5"] {
        let (errors, warnings) = checked(&format!("agent main(x: Float) -> Float:\n    {body}\n"));
        assert!(errors.is_empty() && warnings.is_empty(), "`{body}`: {errors:#?} {warnings:#?}");
    }
}

#[test]
fn a_constant_calc_call_that_reaches_a_float_stop_is_a_warning_not_an_error() {
    let source = "calc share(total: Float, people: Float) -> Float:\n    return total / people\n\nagent main() -> Float:\n    return share(10.0, 0.0)\n";
    let (errors, warnings) = checked(source);
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(warnings.len(), 1, "{warnings:#?}");
    assert!(
        warnings[0].starts_with("[W0215] this arithmetic stops the run every time it is reached: `share(10.0, 0.0)` reaches division by zero: `10.0 / 0.0`"),
        "{}",
        warnings[0]
    );
}

// The failing operations are on lines 4, 6 and 8.
const PROGRAM: &str = "agent main(which: Int) -> Float:
    zero = 0.0
    if which == 1:
        return 1.0 / zero
    if which == 2:
        return 1e308 * (zero + 10.0)
    big = 10.0
    return big.pow(400.0)
";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_stop_names_the_operation_its_values_and_the_line_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("the program compiles");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native(&source, PROGRAM, &ir, None).expect("native build").path;
    for (which, sentence, line) in [
        (1, "division by zero: `1.0 / 0.0`", 4),
        (2, "Float overflow: `1.0e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)", 6),
        (3, "pow() overflows: `10.0.pow(400.0)` does not fit in a Float", 8),
    ] {
        let output = Command::new(&binary).arg(which.to_string()).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "case {which} must stop");
        let mut said = stderr.lines();
        assert_eq!(said.next(), Some(format!("error: arithmetic error: {sentence}").as_str()), "case {which}: {stderr}");
        assert!(said.next().is_some_and(|place| place.trim_start().starts_with("--> ") && place.contains(&format!(":{line}:"))), "case {which}: expected line {line} in:\n{stderr}");
        let error = run_ir_with_runtime(&ir, None, vec![corvid_vm::Value::Int(which)], &Runtime::builder().build())
            .await
            .expect_err("the interpreter stops too");
        assert!(error.to_string().contains(&format!("arithmetic error: {sentence}")), "case {which}: {error}");
    }
}
