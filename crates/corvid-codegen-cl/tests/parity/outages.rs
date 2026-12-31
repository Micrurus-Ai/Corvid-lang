//! `try ... else` catching outages in native code (recoverable failures
//! TE-3). Every program runs on the interpreter and as a compiled binary,
//! and the binary must release every allocation, the outage path
//! included.
//!
//! The failing tool is `echo_string` declared to return `Int`. Natively,
//! the test tools library answers it with text, which does not decode:
//! an unusable reply, an outage. On the interpreter its handler fails
//! with `ToolFailed`, also an outage.

use super::{assert_no_leaks, entry_name, ir_of, run_with_leak_detector, test_tools_lib_path};
use super::build_native_to_disk;
use corvid_runtime::{ProgrammaticApprover, Runtime, RuntimeError};
use std::sync::Arc;

const TOOLS: &str = "tool echo_string(s: String) -> Int\ntool greet_string(name: String) -> String\ntool grounded_echo(s: String) -> Grounded<Int>\n\n";

fn interpret(ir: &corvid_ir::IrFile) -> Result<corvid_vm::Value, corvid_vm::InterpError> {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("echo_string", |_args| async move {
            Err(RuntimeError::ToolFailed { tool: "echo_string".into(), message: "the lookup service is down".into() })
        })
        .tool("grounded_echo", |_args| async move {
            Err(RuntimeError::ToolFailed { tool: "grounded_echo".into(), message: "the source is down".into() })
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

fn compile(ir: &corvid_ir::IrFile, dir: &tempfile::TempDir) -> std::path::PathBuf {
    build_native_to_disk(ir, "corvid_parity_test", &dir.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link")
}

/// Both tiers print the same text, and the binary leaks nothing.
#[track_caller]
fn assert_parity(body: &str) -> String {
    let src = format!("{TOOLS}{body}");
    let ir = ir_of(&src);
    let value = interpret(&ir).expect("interpreter run");
    let agent = ir.agents.iter().find(|agent| agent.name == entry_name(&ir)).expect("entry agent");
    let interpreted = corvid_vm::printed_result(&ir, agent, &value);
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr} src=\n{src}");
    let compiled = stdout.trim_end_matches(['\r', '\n']).to_string();
    assert_eq!(compiled, interpreted, "the tiers disagree; src=\n{src}");
    assert_no_leaks(&stderr, &src);
    compiled
}

#[test]
fn an_outage_two_agent_calls_deep_takes_the_fallback_and_releases_what_was_held() {
    let out = assert_parity(
        r#"
agent broken(name: String) -> Int:
    held = "held " + name
    n = echo_string(held)
    return n + held.length()

agent cover(name: String) -> String:
    prefix = "cover-" + name
    return prefix + (broken(name) + 1).to_string()

agent main() -> String:
    a = try cover("x") else "fallback"
    b = try greet_string("ok") else "unused"
    c = try broken("y") on error retry 3 times backoff linear 1 else -1
    return a + " | " + b + " | " + c.to_string()
"#,
    );
    assert_eq!(out, "fallback | hi ok | -1");
}

#[test]
fn a_fallback_can_call_a_tool_and_an_outage_inside_an_expression_releases_its_operands() {
    let out = assert_parity(
        r#"
agent broken(name: String) -> Int:
    return echo_string(name)

agent main() -> String:
    label = "total: " + (try (broken("a") + broken("b")).to_string() else greet_string("fallback"))
    nested = try (try broken("c") else 5) + broken("d") else 7
    return label + " " + nested.to_string()
"#,
    );
    assert_eq!(out, "total: hi fallback 7");
}

#[test]
fn a_try_whose_body_cannot_fail_returns_its_value() {
    let out = assert_parity(
        r#"
agent main() -> String:
    greeting = try greet_string("there") else "unreachable"
    return greeting + "!"
"#,
    );
    assert_eq!(out, "hi there!");
}

#[test]
fn an_outage_nothing_catches_stops_the_program_with_the_failing_call_named() {
    let src = format!(
        "{TOOLS}{}",
        r#"
agent broken(name: String) -> Int:
    return echo_string(name)

agent main() -> Int:
    caught = try broken("a") else 1
    return caught + broken("b")
"#
    );
    let ir = ir_of(&src);
    let error = interpret(&ir).expect_err("the interpreter stops on the uncaught outage");
    assert!(error.is_outage(), "{error}");
    let tmp = tempfile::tempdir().expect("tempdir");
    let output = crate::native_command(compile(&ir, &tmp)).output().expect("run compiled binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "stderr={stderr}");
    assert!(output.stdout.is_empty(), "nothing is printed: {}", String::from_utf8_lossy(&output.stdout));
    assert!(stderr.contains("corvid: unusable reply: tool `echo_string`:"), "the failing call is named: {stderr}");
}

#[test]
fn an_outage_inside_a_match_arm_unwinds_from_the_arm_and_releases_what_it_held() {
    // The first arm is a lone call, checked after the `match`; the second
    // does more around its call, so it is lifted into an agent of its own.
    let out = assert_parity(
        r#"
agent plain(name: Option<String>, prefix: String) -> Int:
    return match name:
        Some(n) -> echo_string(prefix)
        None -> 0

agent around(name: Option<String>, prefix: String) -> Int:
    return match name:
        Some(n) -> echo_string(prefix + n) + n.length()
        None -> 0

agent main() -> String:
    held = "held"
    a = try plain(Some("x"), held) else 1
    b = try around(Some("other"), held) else 2
    c = try around(None, held) else 3
    return held + " " + a.to_string() + " " + b.to_string() + " " + c.to_string()
"#,
    );
    assert_eq!(out, "held 1 2 0");
}

#[test]
fn an_outage_in_a_match_guard_unwinds_before_any_later_arm_runs() {
    // `pick`'s guard fails for a name; the later arms would call
    // `greet_string` and return 9, so a native `match` that went on past
    // the failed guard would print something else.
    let out = assert_parity(
        r#"
agent pick(name: Option<String>) -> Int:
    return match name:
        Some(n) if echo_string(n) > 0 -> 1
        Some(n) if greet_string(n).length() > 0 -> 9
        _ -> 0

agent main() -> String:
    held = "held"
    a = try pick(Some("x")) else 2
    b = try pick(None) else 3
    return held + " " + a.to_string() + " " + b.to_string()
"#,
    );
    assert_eq!(out, "held 2 0");
}

#[test]
fn a_grounded_answer_that_fails_takes_the_fallback_without_attesting_a_value() {
    let out = assert_parity(
        r#"
agent sourced(name: String) -> Int:
    doc = grounded_echo(name)
    return doc.unwrap_discarding_sources() + 1

agent main() -> String:
    return (try sourced("a") else 9).to_string()
"#,
    );
    assert_eq!(out, "9");
}


/// A prompt whose reply never fits its declared type is an unusable
/// reply, an outage on both tiers (recoverable failures TE-3c): the mock
/// model answers text where an `Int` is declared, through every repair
/// attempt.
#[test]
fn a_prompt_whose_reply_never_fits_takes_the_fallback_on_both_tiers() {
    let src = r#"
prompt estimate(item: String) -> Int:
    "How many minutes does {item} take?"

agent plan(item: String) -> Int:
    held = "plan for " + item
    minutes = estimate(item)
    return minutes + held.length()

agent main() -> Int:
    return (try plan("laundry") else 15) + (try estimate("dishes") else 5)
"#;
    let ir = ir_of(src);
    let mock = corvid_runtime::MockAdapter::new("mock-1").reply("estimate", serde_json::json!("about an hour"));
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(mock))
        .default_model("mock-1")
        .build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    assert_eq!(interpreted, corvid_vm::Value::Int(20));

    let tmp = tempfile::tempdir().expect("tempdir");
    let output = crate::native_command(compile(&ir, &tmp))
        .env("CORVID_DEBUG_ALLOC", "1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "about an hour")
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run compiled binary");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "compiled binary failed: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "20", "stderr={stderr}");
    assert_no_leaks(&stderr, src);
}

/// A Rust `#[tool]` that returns `Err` is a failed call, an outage, on
/// both tiers: natively the test tools library's `lookup_or_fail`
/// returns `Err` for an empty name, and on the interpreter its handler
/// fails the same way.
#[test]
fn a_rust_tool_that_returns_err_is_caught_and_one_that_returns_ok_is_not() {
    let src = r#"
tool lookup_or_fail(name: String) -> Int

agent main() -> String:
    found = try lookup_or_fail("abc") else -1
    missing = try lookup_or_fail("") else -1
    return found.to_string() + " " + missing.to_string()
"#;
    let ir = ir_of(src);
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("lookup_or_fail", |args| async move {
            let name = args[0].as_str().unwrap_or_default().to_string();
            if name.is_empty() {
                Err(RuntimeError::ToolFailed { tool: "lookup_or_fail".into(), message: "the lookup service is down".into() })
            } else {
                Ok(serde_json::json!(name.chars().count()))
            }
        })
        .build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    assert_eq!(interpreted, corvid_vm::Value::String("3 -1".into()));
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), "3 -1", "stderr={stderr}");
    assert_no_leaks(&stderr, src);
}

/// An `approve`'s arguments are evaluated before the approval is asked,
/// so an outage in one unwinds before anyone is asked, on both tiers.
#[test]
fn an_outage_in_an_approve_argument_unwinds_before_the_approval_is_asked() {
    let out = assert_parity(
        r#"
agent refund(name: String) -> Int:
    approve IssueRefund(echo_string(name))
    return 1

agent main() -> String:
    return (try refund("a") else 7).to_string()
"#,
    );
    assert_eq!(out, "7");
}

fn interpret_with_slow_tool(ir: &corvid_ir::IrFile) -> Result<corvid_vm::Value, corvid_vm::InterpError> {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("slow_answer", |args| async move {
            let ms = args[0].as_i64().unwrap_or(0);
            tokio::time::sleep(std::time::Duration::from_millis(ms.max(0) as u64)).await;
            Ok(serde_json::json!(ms))
        })
        .build();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(ir, entry_name(ir), vec![], &runtime).await })
}

/// `try ... timeout` in native code (TE-3e): a call that takes longer than
/// the deadline is a timeout, an outage, caught by `else`; one that
/// finishes in time gives its answer; with `retry`, each attempt has its
/// own deadline.
#[test]
fn a_call_past_the_timeout_takes_the_fallback_and_one_in_time_answers() {
    let src = r#"
tool slow_answer(ms: Int) -> Int

agent main() -> String:
    late = try slow_answer(400) timeout 30 else -1
    quick = try slow_answer(1) timeout 3000 else -1
    retried = try slow_answer(400) timeout 30 on error retry 2 times backoff linear 1 else -2
    return late.to_string() + " " + quick.to_string() + " " + retried.to_string()
"#;
    let ir = ir_of(src);
    let value = interpret_with_slow_tool(&ir).expect("interpreter run");
    assert_eq!(value, corvid_vm::Value::String("-1 1 -2".into()));
    let tmp = tempfile::tempdir().expect("tempdir");
    let binary = compile(&ir, &tmp);
    let start = crate::time_to_start_and_end_a_built_program();
    let started = std::time::Instant::now();
    let (stdout, stderr, status) = run_with_leak_detector(&binary);
    let took = started.elapsed();
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), "-1 1 -2", "stderr={stderr}");
    // Four 400 ms calls, one after another, would take 1.6 s past the
    // program's start and end. Each is cut off at 30 ms instead; the calls
    // given up on finish in the background, and the program waits for
    // them before it exits.
    assert!(took < start + std::time::Duration::from_millis(1200), "the slow calls were cut off: {took:?}, where a program that waits for nothing takes {start:?}");
    assert_no_leaks(&stderr, src);
}

#[test]
fn a_timeout_nothing_catches_stops_the_program_naming_the_bound() {
    let src = r#"
tool slow_answer(ms: Int) -> Int

agent main() -> Int:
    return try slow_answer(400) timeout 30
"#;
    let ir = ir_of(src);
    let error = interpret_with_slow_tool(&ir).expect_err("the interpreter stops on the timeout");
    assert!(error.to_string().contains("timed out after 30ms"), "{error}");
    let tmp = tempfile::tempdir().expect("tempdir");
    let output = crate::native_command(compile(&ir, &tmp)).output().expect("run compiled binary");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "stderr={stderr}");
    assert!(stderr.contains("timed out after 30ms"), "{stderr}");
}

/// Nested timeouts belong to the `try` that set them, as on the
/// interpreter, where an outer try's timeout cancels everything inside
/// it: the nearer deadline fires, and only its own `try` (or one outside
/// it) catches it.
#[test]
fn a_nested_timeout_is_caught_by_the_try_whose_deadline_fired() {
    let src = r#"
tool slow_answer(ms: Int) -> Int

agent long_inner() -> Int:
    return try slow_answer(400) timeout 10000 else -1

agent short_inner() -> Int:
    return try slow_answer(400) timeout 30 else -1

agent untimed_inner() -> Int:
    return try slow_answer(400) else -1

agent main() -> String:
    outer_fires = try long_inner() timeout 30 else -2
    inner_fires = try short_inner() timeout 10000 else -2
    untimed = try untimed_inner() timeout 30 else -3
    return outer_fires.to_string() + " " + inner_fires.to_string() + " " + untimed.to_string()
"#;
    let ir = ir_of(src);
    let value = interpret_with_slow_tool(&ir).expect("interpreter run");
    assert_eq!(value, corvid_vm::Value::String("-2 -1 -3".into()));
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), "-2 -1 -3", "stderr={stderr}");
    assert_no_leaks(&stderr, src);
}

/// `?` inside a timed `try` returns from the agent from inside the
/// attempt, and ends the attempt's deadline as it goes: the untimed
/// 100 ms call after it would otherwise meet the 50 ms deadline left
/// behind and stop the program.
#[test]
fn a_question_mark_inside_a_timed_try_ends_its_deadline() {
    let src = r#"
tool slow_answer(ms: Int) -> Int

agent half(n: Int) -> Option<Int>:
    if n > 0:
        return Some(n)
    return None

agent bounded(n: Int) -> Option<Int>:
    value = try half(n)? + slow_answer(1) timeout 50 else 0
    return Some(value)

agent main() -> String:
    some = bounded(4)
    none = bounded(0)
    after = slow_answer(100)
    return some.to_json() + " " + none.to_json() + " " + after.to_string()
"#;
    let ir = ir_of(src);
    let value = interpret_with_slow_tool(&ir).expect("interpreter run");
    assert_eq!(value, corvid_vm::Value::String("5 null 100".into()));
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), "5 null 100", "stderr={stderr}");
    assert_no_leaks(&stderr, src);
}


/// `else failure -> ...` in native code (failure values FV-2): the
/// fallback reads the same `Failure` on both tiers, kind, call and
/// message, matches on its kind, and the binary releases the record.
#[test]
fn a_fallback_reads_the_same_failure_on_both_tiers() {
    let src = r#"
tool lookup_or_fail(name: String) -> Int
tool slow_answer(ms: Int) -> Int

agent kind_name(failure: Failure) -> String:
    return match failure.kind:
        Tool -> "Tool"
        Model -> "Model"
        Database -> "Database"
        Timeout -> "Timeout"
        Unusable -> "Unusable"

agent describe(failure: Failure) -> String:
    return kind_name(failure) + "|" + failure.call + "|" + failure.message

agent main() -> String:
    failed = try lookup_or_fail("").to_string() else failure -> describe(failure)
    late = try slow_answer(400).to_string() timeout 30 else failure -> describe(failure)
    found = try lookup_or_fail("abc").to_string() else failure -> describe(failure)
    return failed + " / " + late + " / " + found
"#;
    let ir = ir_of(src);
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("lookup_or_fail", |args| async move {
            let name = args[0].as_str().unwrap_or_default().to_string();
            if name.is_empty() {
                Err(RuntimeError::ToolFailed { tool: "lookup_or_fail".into(), message: "the lookup service is down".into() })
            } else {
                Ok(serde_json::json!(name.chars().count()))
            }
        })
        .tool("slow_answer", |args| async move {
            let ms = args[0].as_i64().unwrap_or(0);
            tokio::time::sleep(std::time::Duration::from_millis(ms.max(0) as u64)).await;
            Ok(serde_json::json!(ms))
        })
        .build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    let expected = "Tool|lookup_or_fail|tool `lookup_or_fail` failed: the lookup service is down / Timeout|slow_answer|timed out after 30ms / 3";
    assert_eq!(interpreted, corvid_vm::Value::String(expected.into()));
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), expected, "stderr={stderr}");
    assert_no_leaks(&stderr, src);
}

/// A tool answer that does not fit its declared type is an `Unusable`
/// failure naming the tool, natively. (The interpreter's handler for
/// `echo_string` fails outright instead, so this one runs natively only.)
#[test]
fn an_answer_that_does_not_fit_is_an_unusable_failure_natively() {
    let src = format!(
        "{TOOLS}agent kind_name(failure: Failure) -> String:\n    return match failure.kind:\n        Unusable -> \"Unusable\"\n        _ -> \"other\"\n\nagent main() -> String:\n    return try echo_string(\"x\").to_string() else failure -> failure.call + \" \" + kind_name(failure)\n"
    );
    let ir = ir_of(&src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), "echo_string Unusable", "stderr={stderr}");
    assert_no_leaks(&stderr, &src);
}

/// A tool answer that does not fit its declared type is the same
/// `Unusable` failure, word for word, on both tiers.
#[test]
fn an_unusable_answer_reads_the_same_message_on_both_tiers() {
    let src = format!("{TOOLS}agent main() -> String:\n    return try echo_string(\"x\").to_string() else failure -> failure.message\n");
    let ir = ir_of(&src);
    // The test tools library's `echo_string` answers with its text; the
    // interpreter's handler does the same here.
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("echo_string", |args| async move { Ok(args[0].clone()) })
        .build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    let corvid_vm::Value::String(message) = interpreted else { panic!("text expected") };
    assert!(message.starts_with("unusable reply: tool `echo_string`: "), "{message}");
    let tmp = tempfile::tempdir().expect("tempdir");
    let (stdout, stderr, status) = run_with_leak_detector(&compile(&ir, &tmp));
    assert!(status.success(), "compiled binary failed: {stderr}");
    assert_eq!(stdout.trim(), message.as_ref() as &str, "stderr={stderr}");
    assert_no_leaks(&stderr, &src);
}

/// An outage raised inside a lambda that a native list method runs is
/// caught by the `try` around it, on both tiers (recoverable failures
/// TE-3f): the lambda's body is lifted into an agent whose outage unwinds,
/// the slot is tested after `map`, and no later item runs once one failed.
/// Native code refused this `try` by name before.
#[test]
fn an_outage_inside_a_lambda_that_map_runs_is_caught_by_the_try_around_it() {
    let out = assert_parity(
        r#"
agent lookup(n: Int) -> Int:
    return echo_string("item") + n

agent main() -> Int:
    return try [1, 2, 3].map(fn (n) -> lookup(n)).length() else 99
"#,
    );
    assert_eq!(out, "99");
}

/// The same for a lambda `map` calls: the call through the closure is
/// tested, and the outage reaches the `try` around it.
#[test]
fn an_outage_inside_a_lambda_map_calls_is_caught_by_the_try_around_it() {
    let out = assert_parity(
        r#"
agent lookup(n: Int) -> Int:
    return echo_string("item") + n

agent main() -> Int:
    return try [2].map(fn (n) -> lookup(n))[0] else 7
"#,
    );
    assert_eq!(out, "7");
}

/// Once an item's lambda has failed, no later item runs: native `map` is
/// a loop whose call of the failing agent unwinds out of it, as the
/// interpreter stops at the first failure (TE-3f). The binary's trace
/// holds one call of the failing tool, not three.
#[test]
fn no_later_item_runs_after_a_lambda_failed() {
    let src = format!(
        "{TOOLS}agent lookup(n: Int) -> Int:\n    return echo_string(\"item\") + n\n\n\
         agent main() -> Int:\n    return try [1, 2, 3].map(fn (n) -> lookup(n)).length() else 99\n"
    );
    let ir = ir_of(&src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let trace = tmp.path().join("trace.jsonl");
    let output = crate::native_command(compile(&ir, &tmp)).env("CORVID_TRACE_PATH", &trace).output().expect("run");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "99");
    let events = corvid_trace_schema::read_events_from_path(&trace).expect("the trace reads");
    let calls = events
        .iter()
        .filter(|event| matches!(event, corvid_trace_schema::TraceEvent::ToolCall { tool, .. } if tool == "echo_string"))
        .count();
    assert_eq!(calls, 1, "the first item's failure stops the rest");
}

/// A lambda that can fail, in a list method over text or records, is
/// caught by the `try` around it on both tiers: native code writes the
/// method as a loop, and the failing call in it is tested as any call
/// is, so the loop stops at the item that failed. `map` fails after it
/// has written an answer into the copy it was making, `filter` after it
/// kept one, `fold` after it has a running value, and the leak check
/// holds that each copy and what it held are released on the way out.
/// Native code refused each `try` before.
#[test]
fn a_lambda_that_fails_partway_through_a_list_of_text_or_records_is_caught_by_the_try_around_it() {
    let out = assert_parity(
        r#"
type Card:
    title: String
    points: Int

agent shout(name: String) -> String:
    if name == "b":
        n = echo_string(name)
        return name + "?"
    return name + "!"

agent keep(card: Card) -> Bool:
    if card.points > 2:
        n = echo_string(card.title)
        return false
    return true

agent main() -> String:
    names = ["a" + "", "b" + "", "c" + ""]
    cards = [Card("one" + "", 1), Card("three" + "", 3)]
    mapped = try names.map(fn (name) -> shout(name)).length() else 90
    kept = try cards.filter(fn (card) -> keep(card)).length() else 80
    joined = try names.fold("", fn (sum, name) -> sum + shout(name)) else "none"
    return names[0] + " " + mapped.to_string() + " " + kept.to_string() + " " + joined + " " + cards[1].title
"#,
    );
    assert_eq!(out, "a 90 80 none three");
}

/// An outage raised in an arm of a `parallel:` block is caught by a `try`
/// around the agent that runs it, on both tiers (recoverable failures
/// TE-3g): the runtime raises the first failed arm's outage at the join,
/// the slot is tested there, and the agent unwinds. Native code refused
/// this `try` by name before.
#[test]
fn an_outage_in_a_parallel_arm_is_caught_by_the_try_around_its_agent() {
    let out = assert_parity(
        r#"
agent failing() -> Int:
    return echo_string("item")

agent steady() -> Int:
    return 2

agent both() -> Int:
    parallel:
        a = failing()
        b = steady()
    return a + b

agent main() -> Int:
    return try both() else 5
"#,
    );
    assert_eq!(out, "5");
}


/// A stream fan-out whose source fails partway fails at that point, and a
/// `try` around it catches the source's failure, as on the interpreter.
/// The items read before the failure, records with text in them included,
/// are released.
#[test]
fn a_stream_fan_out_whose_source_fails_partway_is_caught_by_a_try() {
    let out = assert_parity(
        r#"
type Tick:
    kind: String
    n: Int

agent ticks() -> Stream<Tick>:
    yield Tick("a" + "", 1)
    n = echo_string("x")
    yield Tick("b" + "", n)
    yield Tick("c" + "", 3)

agent numbers() -> Stream<Int>:
    yield 3
    n = echo_string("x")
    yield n
    yield 1

agent group_count() -> Int:
    return ticks().split_by("kind").length()

agent sorted_total() -> Int:
    total = 0
    for n in numbers().ordered_by("sorted"):
        total = total + n
    return total

agent fair_total() -> Int:
    total = 0
    for tick in merge(ticks().split_by("kind")).ordered_by("fair_round_robin"):
        total = total + tick.n
    return total

agent merged_total() -> Int:
    total = 0
    for n in merge([numbers(), numbers()]).ordered_by("fair_round_robin"):
        total = total + n
    return total

agent main() -> String:
    a = try group_count() else -1
    b = try sorted_total() else -2
    c = try fair_total() else -3
    d = try merged_total() else -4
    return a.to_string() + " " + b.to_string() + " " + c.to_string() + " " + d.to_string()
"#,
    );
    assert_eq!(out, "-1 -2 -3 -4");
}

/// A streaming agent that yields a call that can fail, as written, with no
/// name bound first: a `try` around the loop that reads it catches the
/// failure, and the items before it were read, on both engines.
#[test]
fn a_yielded_call_that_fails_is_caught_by_a_try_around_its_reader() {
    let out = assert_parity(
        r#"
agent numbers() -> Stream<Int>:
    yield 3
    yield echo_string("x" + "")
    yield 1

agent total() -> Int:
    sum = 0
    for n in numbers():
        sum = sum + n
    return sum

agent words() -> Stream<String>:
    yield greet_string("a")
    yield greet_string("b")

agent joined() -> String:
    text = ""
    for word in words():
        text = text + word + ";"
    return text

agent main() -> String:
    a = try total() else -1
    b = try joined() else "none"
    return a.to_string() + " " + b
"#,
    );
    assert_eq!(out, "-1 hi a;hi b;");
}
