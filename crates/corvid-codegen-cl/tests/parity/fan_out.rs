//! `parallel for` in native code (native parallel arms NP-4). Each program
//! runs on the interpreter and as a compiled binary, under the leak
//! detector: the body borrows the locals it reads, the runtime hands each
//! run its item, and the results come back as one list in the items'
//! order.

use super::{assert_no_leaks, assert_parity, entry_name, ir_of, run_with_leak_detector, test_tools_lib_path};
use super::build_native_to_disk;
use corvid_runtime::{ProgrammaticApprover, Runtime, RuntimeError};
use std::sync::Arc;

const TOOLS: &str = "tool echo_string(s: String) -> Int\ntool greet_string(name: String) -> String\n\n";

/// The interpreter's answer, with `echo_string` failing as the test tools
/// library's answer does natively (text where an `Int` is declared).
fn interpret(ir: &corvid_ir::IrFile) -> Result<corvid_vm::Value, corvid_vm::InterpError> {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("echo_string", |_args| async move {
            Err(RuntimeError::ToolFailed { tool: "echo_string".into(), message: "the lookup service is down".into() })
        })
        .tool("greet_string", |args| async move {
            Ok(serde_json::json!(format!("hi {}", args[0].as_str().unwrap_or_default())))
        })
        .build();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(ir, entry_name(ir), vec![], &runtime).await })
}

fn run_native(ir: &corvid_ir::IrFile) -> (String, String, std::process::ExitStatus) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin = build_native_to_disk(ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    run_with_leak_detector(&bin)
}

/// Both tiers print the same text, and the binary leaks nothing.
#[track_caller]
fn assert_same_text(src: &str) -> String {
    let ir = ir_of(src);
    let agent = ir.agents.iter().find(|agent| agent.name == entry_name(&ir)).expect("entry agent");
    let interpreted = corvid_vm::printed_result(&ir, agent, &interpret(&ir).expect("interpreter run"));
    let (stdout, stderr, status) = run_native(&ir);
    assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr}");
    let compiled = stdout.trim_end_matches(['\r', '\n']).to_string();
    assert_eq!(compiled, interpreted, "the tiers disagree; stderr={stderr}");
    assert_no_leaks(&stderr, src);
    compiled
}

/// The body reads its item and a captured local; the results keep the
/// items' order whatever order the runs finish in.
#[test]
fn results_come_back_in_the_items_order() {
    assert_parity(
        "\
agent scale(n: Int, by: Int) -> Int:
    return n * by

agent main() -> Int:
    by = 3
    items = [1, 2, 3]
    out = parallel for n in items, at most 2:
        scale(n, by)
    return out[0] * 100 + out[1] * 10 + out[2]
",
        369,
    );
}

/// The items are computed in place, the body is an expression rather than
/// one call, and a body that never reads its item still runs once each.
#[test]
fn the_body_is_any_expression_over_computed_items() {
    assert_parity(
        "\
agent main() -> Int:
    base = 10
    sums = parallel for n in [1, 2] + [3], at most 8:
        n * n + base
    ones = parallel for n in sums, at most 1:
        1
    return sums[0] + sums[1] + sums[2] + ones.length()
",
        47,
    );
}

/// Counted items and counted results: each run borrows a captured
/// `String` and its own item, and the list owns the tools' answers.
#[test]
fn runs_share_a_captured_string_and_answer_strings() {
    let src = format!(
        "{TOOLS}\
agent main() -> String:
    mark = \"!\" + \"!\"
    names = [\"ada\", \"grace\" + \" hopper\", \"edsger\"]
    greetings = parallel for name in names, at most 2:
        greet_string(name + mark)
    return greetings[0] + \" / \" + greetings[1] + \" / \" + greetings[2]
"
    );
    let out = assert_same_text(&src);
    assert!(out.contains("grace hopper!!"), "{out}");
}

/// No items, no runs: the answer is an empty list.
#[test]
fn no_items_answer_an_empty_list() {
    let src = format!(
        "{TOOLS}\
agent main() -> Int:
    names: List<String> = []
    greetings = parallel for name in names, at most 4:
        greet_string(name)
    return greetings.length()
"
    );
    assert_eq!(assert_same_text(&src), "0");
}

/// An item whose tool fails fails the fan-out, as on the interpreter: with
/// no `try` around it the program stops, naming the failing call.
#[test]
fn a_failing_item_stops_the_program_as_on_the_interpreter() {
    let src = format!(
        "{TOOLS}\
agent main() -> Int:
    sizes = parallel for word in [\"fine\", \"down\"], at most 2:
        echo_string(word)
    return sizes[0]
"
    );
    let ir = ir_of(&src);
    assert!(interpret(&ir).is_err(), "the interpreter fails the fan-out");
    let (stdout, stderr, status) = run_native(&ir);
    assert!(!status.success(), "the compiled fan-out should fail: stdout={stdout} stderr={stderr}");
    assert!(stderr.contains("echo_string"), "the failure names the call: {stderr}");
}

/// A `try` around an agent whose fan-out fails takes its fallback, and
/// everything the fan-out held is released: the items, the captured text
/// and the results of the runs that finished.
#[test]
fn a_try_catches_a_failed_fan_out_and_nothing_leaks() {
    let src = format!(
        "{TOOLS}\
agent sizes(words: List<String>, mark: String) -> Int:
    out = parallel for word in words, at most 2:
        echo_string(word + mark)
    return out.length()

agent main() -> Int:
    mark = \"?\" + \"?\"
    return try sizes([\"a\" + \"b\", \"c\"], mark) else -1
"
    );
    assert_eq!(assert_same_text(&src), "-1");
}

/// A limit outside 1 to 256 stops the program before any item runs, with
/// the interpreter's reason.
#[test]
fn a_limit_out_of_range_stops_the_program_with_the_interpreters_reason() {
    let src = "\
agent double(n: Int) -> Int:
    return n * 2

agent main() -> Int:
    limit = 3 - 3
    out = parallel for n in [1, 2], at most limit:
        double(n)
    return out[0]
";
    let ir = ir_of(src);
    let error = interpret(&ir).expect_err("the interpreter refuses the limit").to_string();
    let reason = corvid_runtime::parallel_group::fan_out_limit_message(0);
    assert!(error.contains(&reason), "{error}");
    let (stdout, stderr, status) = run_native(&ir);
    assert!(!status.success(), "the compiled fan-out should stop: stdout={stdout} stderr={stderr}");
    assert!(stderr.contains(&reason), "expected `{reason}`; stderr={stderr}");
}

/// Compiled runs wait at once, up to the limit: three calls of 500 ms each
/// under `at most 3` take about 500 ms, and under `at most 1` they queue.
#[test]
fn compiled_runs_wait_at_once_up_to_the_limit() {
    let program = |limit: usize| {
        format!(
            "\
tool slow_answer(ms: Int) -> Int

agent main() -> Int:
    out = parallel for ms in [500, 500, 500], at most {limit}:
        slow_answer(ms)
    return out[0] + out[1] + out[2]
"
        )
    };
    let timed = |limit: usize| {
        let src = program(limit);
        let ir = ir_of(&src);
        let tmp = tempfile::tempdir().expect("tempdir");
        let bin =
            build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
                .expect("compile + link");
        let started = std::time::Instant::now();
        let (stdout, stderr, status) = run_with_leak_detector(&bin);
        let took = started.elapsed();
        assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr}");
        assert_eq!(stdout.trim(), "1500", "stderr={stderr}");
        assert_no_leaks(&stderr, &src);
        took
    };
    // In sequence the calls alone take 1.5 s past the program's start and
    // end; at once, 0.5 s.
    let start = crate::time_to_start_and_end_a_built_program();
    let together = timed(3);
    assert!(together < start + std::time::Duration::from_millis(1100), "the runs did not wait at once: {together:?}, where a program that waits for nothing takes {start:?}");
    let queued = timed(1);
    assert!(queued >= std::time::Duration::from_millis(1500), "`at most 1` ran more than one at a time: {queued:?}");
}
