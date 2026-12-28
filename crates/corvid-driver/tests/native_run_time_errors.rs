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
        assert!(stops_at(&stderr, &format!("arithmetic error: {cause}"), line), "case {which}: expected `{cause}` at line {line} in:\n{stderr}");
        // The interpreter gives the same cause for the same input.
        let error = run_ir_with_runtime(&ir, None, vec![Value::Int(which)], &Runtime::builder().build()).await.expect_err("the interpreter stops too");
        assert!(error.to_string().contains(cause), "case {which}: interpreter said `{error}`, native said `{cause}`");
    }
}

// `range` builds its list on line 3: the range is kept as a value, so it
// is built (a loop over the call itself counts without a list).
const RANGE: &str = "agent main(end: Int) -> Int:
    total = 0
    numbers = range(0, end)
    for n in numbers:
        total = total + n
    return total
";

/// A range more than a list can hold is refused before it is built, with
/// the same sentence on both engines, and a built program names the line.
/// Before, the interpreter panicked while it allocated and a built program
/// aborted with nothing said.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_range_too_large_to_hold_is_refused_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, RANGE).unwrap();
    let ir = compile_to_ir_with_config_at_path(RANGE, &source, None).expect("the program compiles");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native(&source, RANGE, &ir, None).expect("native build").path;
    let interpreted = |end: i64| {
        let ir = ir.clone();
        async move { run_ir_with_runtime(&ir, None, vec![Value::Int(end)], &Runtime::builder().build()).await }
    };

    // A range a list holds runs alike.
    let output = Command::new(&binary).arg("4").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "6", "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(interpreted(4).await.expect("the interpreter runs it"), Value::Int(6));

    let end = i64::MAX;
    let sentence = corvid_runtime::list_size::range_length(0, end).expect_err("no list holds it");
    assert_eq!(sentence, format!("`range(0, {end})` asks for {end} numbers, more than a list can hold (at most {})", corvid_runtime::list_size::MOST_ITEMS));
    let output = Command::new(&binary).arg(end.to_string()).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the built program stops");
    assert!(stops_at(&stderr, &format!("arithmetic error: {sentence}"), 3), "{stderr}");
    let error = interpreted(end).await.expect_err("the interpreter stops too");
    assert!(error.to_string().contains(&sentence), "the interpreter said `{error}`");
}

/// A range a list can hold but memory cannot supply stops with the same
/// sentence on both engines, naming the range, and a built program names
/// the line. Before, the interpreter aborted with Rust's "memory allocation
/// failed" and a built program exited with the C runtime's "out of memory"
/// line, so a built server never ended the run's record. 10^18 numbers is
/// 8 * 10^18 bytes natively and more in the interpreter: past what any
/// machine can address, so the memory is refused when it is asked for on
/// every system, never given and then taken away by the operating system.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_range_memory_cannot_supply_is_refused_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, RANGE).unwrap();
    let ir = compile_to_ir_with_config_at_path(RANGE, &source, None).expect("the program compiles");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native(&source, RANGE, &ir, None).expect("native build").path;

    let end: i64 = 1_000_000_000_000_000_000;
    corvid_runtime::list_size::range_length(0, end).expect("a list can hold the count");
    let sentence = corvid_runtime::list_size::range_out_of_memory(0, end);
    let output = Command::new(&binary).arg(end.to_string()).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the built program stops");
    assert!(stops_at(&stderr, &sentence, 3), "{stderr}");
    let error = run_ir_with_runtime(&ir, None, vec![Value::Int(end)], &Runtime::builder().build())
        .await
        .expect_err("the interpreter stops too");
    assert!(error.to_string().contains(&sentence), "the interpreter said `{error}`");
}

// A loop over `range` itself, with a range no list holds, stopped after
// three passes; a range that ends at the largest `Int`; and a body that
// sets the loop's variable, which the next pass does not see.
const COUNTED: &str = "agent main(which: Int) -> Int:
    big = 9223372036854775807
    passes = 0
    if which == 1:
        for n in range(0, big):
            passes = passes + 1
            if passes == 3:
                break
        return passes
    last = 0
    if which == 2:
        for n in range(big - 2, big):
            passes = passes + 1
            last = n
        return passes * 1000 + (big - last)
    for n in range(0, 4):
        n = 100
        passes = passes + 1
    return passes
";

/// `for n in range(a, b)` counts without building a list, on both engines,
/// so a loop runs over any range an `Int` allows. Before, the loop built the
/// whole list first, and a range no list holds was refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loop_over_a_range_counts_without_a_list_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, COUNTED).unwrap();
    let ir = compile_to_ir_with_config_at_path(COUNTED, &source, None).expect("the program compiles");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native(&source, COUNTED, &ir, None).expect("native build").path;
    for (which, expected) in [(1, 3), (2, 2001), (3, 4)] {
        let output = Command::new(&binary).arg(which.to_string()).output().unwrap();
        assert!(output.status.success(), "case {which}: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected.to_string(), "case {which}, built");
        let interpreted = run_ir_with_runtime(&ir, None, vec![Value::Int(which)], &Runtime::builder().build()).await.expect("the interpreter runs it");
        assert_eq!(interpreted, Value::Int(expected), "case {which}, interpreted");
    }
}

/// Whether `stderr` is a stop the interpreter's way: `error:` and `words`,
/// then the place, naming line `line` of the program's file.
fn stops_at(stderr: &str, words: &str, line: usize) -> bool {
    let mut lines = stderr.lines().filter(|shown| !shown.starts_with('\u{21bb}'));
    lines.next() == Some(&format!("error: {words}")) && lines.next().is_some_and(|place| place.trim_start().starts_with("--> ") && place.contains(&format!(":{line}:")))
}
