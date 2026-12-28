use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_runtime::{
    llm::mock::MockAdapter, ProgrammaticApprover, ReplayDifferentialReport, Runtime, TraceEvent,
};
use corvid_syntax::{lex, parse_file};
use corvid_trace_schema::{read_events_from_path, write_events_to_path};
use corvid_types::typecheck;
use corvid_vm::{run_agent, Value};
use serde_json::json;

const SIMPLE_SRC: &str = r#"
tool answer() -> Int

prompt decide_refund(amount: Int) -> Bool:
    """Should refund {amount}?"""

agent refund_bot() -> Bool:
    amount = answer()
    return decide_refund(amount)
"#;

const DRIFT_SRC: &str = r#"
prompt choose_label() -> String:
    """Choose a label."""

agent drift_bot() -> String:
    label = choose_label()
    approve UseLabel(label)
    return label
"#;

fn ir_of(src: &str) -> corvid_ir::IrFile {
    let tokens = lex(src).expect("lex");
    let (file, parse_errors) = parse_file(&tokens);
    assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve errors: {:?}", resolved.errors);
    let checked = typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "type errors: {:?}", checked.errors);
    lower(&file, &resolved, &checked)
}

fn entry_name(ir: &corvid_ir::IrFile) -> &str {
    if ir.agents.len() == 1 {
        &ir.agents[0].name
    } else {
        ir.agents
            .iter()
            .find(|agent| agent.name == "main")
            .map(|agent| agent.name.as_str())
            .expect("entry agent")
    }
}

fn test_tools_lib_path() -> PathBuf {
    corvid_test_paths::linked_test_tools_staticlib()
}

fn workspace_root() -> PathBuf {
    corvid_test_paths::workspace_root()
}

fn ensure_runtime_staticlib() {
    let status = Command::new("cargo")
        .arg("build")
        .arg("-p")
        .arg("corvid-runtime")
        .current_dir(workspace_root())
        .status()
        .expect("build corvid-runtime");
    assert!(status.success(), "building corvid-runtime failed");
}

fn interpreter_runtime(trace_dir: &Path) -> Runtime {
    Runtime::builder()
        .tool("answer", |_args| async move { Ok(json!(42)) })
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply("decide_refund", json!(true))))
        .default_model("mock-1")
        .trace_to(trace_dir)
        .build()
}

async fn run_interpreter(trace_dir: &Path) -> (Value, PathBuf) {
    let runtime = interpreter_runtime(trace_dir);
    let ir = ir_of(SIMPLE_SRC);
    let result = run_agent(&ir, entry_name(&ir), vec![], &runtime)
        .await
        .expect("interpreter run");
    let trace_path = runtime.tracer().path().to_path_buf();
    (result, trace_path)
}

fn build_native(ir: &corvid_ir::IrFile, bin_path: &Path) -> PathBuf {
    ensure_runtime_staticlib();
    let tool_lib = if ir
        .tools
        .iter()
        .any(|tool| tool.name.as_str() == "answer")
    {
        Some(test_tools_lib_path())
    } else {
        None
    };
    let libs: Vec<&Path> = tool_lib
        .iter()
        .map(|path| path.as_path())
        .collect();
    build_native_to_disk(ir, "corvid_replay_differential", bin_path, &libs).expect("compile native binary")
}

fn llm_result_step(trace_path: &Path, prompt: &str) -> usize {
    read_events_from_path(trace_path)
        .unwrap()
        .iter()
        .position(|event| {
            matches!(
                event,
                TraceEvent::LlmResult {
                    prompt: expected_prompt,
                    ..
                } if expected_prompt == prompt
            )
        })
        .unwrap()
        + 1
}

fn approval_step(trace_path: &Path, label: &str) -> usize {
    read_events_from_path(trace_path)
        .unwrap()
        .iter()
        .position(|event| {
            matches!(
                event,
                TraceEvent::ApprovalRequest {
                    label: expected_label,
                    ..
                } if expected_label == label
            )
        })
        .unwrap()
        + 1
}

fn run_native_binary(
    bin: &Path,
    trace_path: &Path,
    replay_trace: Option<&Path>,
    replay_model: Option<&str>,
    report_path: Option<&Path>,
    replies_json: &str,
) -> std::process::Output {
    let mut cmd = Command::new(bin);
    cmd.env("CORVID_TRACE_PATH", trace_path)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies_json)
        .env("CORVID_APPROVE_AUTO", "1")
        .env("CORVID_TEST_TOOL_ANSWER", "42");
    if let Some(replay_trace) = replay_trace {
        cmd.env("CORVID_REPLAY_TRACE_PATH", replay_trace);
    }
    if let Some(replay_model) = replay_model {
        cmd.env("CORVID_REPLAY_MODEL", replay_model);
    }
    if let Some(report_path) = report_path {
        cmd.env("CORVID_REPLAY_DIFFERENTIAL_REPORT_PATH", report_path);
    }
    cmd.output().expect("run native binary")
}

fn read_report(path: &Path) -> ReplayDifferentialReport {
    serde_json::from_slice(&std::fs::read(path).expect("read report")).expect("parse report")
}

#[test]
fn native_differential_replay_with_matching_result_has_empty_report() {
    let ir = ir_of(SIMPLE_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let bin_path = tmp.path().join("refund_native");
    let produced = build_native(&ir, &bin_path);

    let recorded_trace = tmp.path().join("recorded.jsonl");
    let recorded = run_native_binary(
        &produced,
        &recorded_trace,
        None,
        None,
        None,
        "{\"decide_refund\":true}",
    );
    assert!(recorded.status.success(), "record run should succeed");

    let replay_trace = tmp.path().join("replayed.jsonl");
    let report_path = tmp.path().join("report.json");
    let replayed = run_native_binary(
        &produced,
        &replay_trace,
        Some(&recorded_trace),
        Some("mock-2"),
        Some(&report_path),
        "{\"decide_refund\":true}",
    );
    assert!(
        replayed.status.success(),
        "differential replay should succeed\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&replayed.stdout),
        String::from_utf8_lossy(&replayed.stderr)
    );
    assert_eq!(recorded.stdout, replayed.stdout);
    assert!(read_report(&report_path).is_empty());
}

#[test]
fn native_differential_llm_divergence_is_reported() {
    let ir = ir_of(SIMPLE_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let bin_path = tmp.path().join("refund_native");
    let produced = build_native(&ir, &bin_path);

    let recorded_trace = tmp.path().join("recorded.jsonl");
    let recorded = run_native_binary(
        &produced,
        &recorded_trace,
        None,
        None,
        None,
        "{\"decide_refund\":true}",
    );
    assert!(recorded.status.success(), "record run should succeed");

    let replay_trace = tmp.path().join("replayed.jsonl");
    let report_path = tmp.path().join("report.json");
    let replayed = run_native_binary(
        &produced,
        &replay_trace,
        Some(&recorded_trace),
        Some("mock-2"),
        Some(&report_path),
        "{\"decide_refund\":false}",
    );
    assert!(replayed.status.success(), "differential replay should succeed");
    let report = read_report(&report_path);
    assert_eq!(report.llm_divergences.len(), 1);
    assert_eq!(report.llm_divergences[0].step, llm_result_step(&recorded_trace, "decide_refund"));
    assert_eq!(report.llm_divergences[0].recorded, json!(true));
    assert_eq!(report.llm_divergences[0].live, json!(false));
}

#[test]
fn native_differential_tracks_downstream_drift_through_approval_substitution() {
    let ir = ir_of(DRIFT_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let bin_path = tmp.path().join("drift_native");
    let produced = build_native(&ir, &bin_path);

    let recorded_trace = tmp.path().join("recorded.jsonl");
    let recorded = run_native_binary(
        &produced,
        &recorded_trace,
        None,
        None,
        None,
        "{\"choose_label\":\"std\"}",
    );
    assert!(recorded.status.success(), "record run should succeed");
    assert!(String::from_utf8_lossy(&recorded.stdout).contains("std"));

    let replay_trace = tmp.path().join("replayed.jsonl");
    let report_path = tmp.path().join("report.json");
    let replayed = run_native_binary(
        &produced,
        &replay_trace,
        Some(&recorded_trace),
        Some("mock-2"),
        Some(&report_path),
        "{\"choose_label\":\"vip\"}",
    );
    assert!(replayed.status.success(), "differential replay should succeed");
    assert!(String::from_utf8_lossy(&replayed.stdout).contains("vip"));

    let report = read_report(&report_path);
    assert_eq!(report.llm_divergences.len(), 1);
    assert_eq!(report.substitution_divergences.len(), 1);
    assert_eq!(
        report.substitution_divergences[0].step,
        approval_step(&recorded_trace, "UseLabel")
    );
    assert!(report.run_completion_divergence.is_some());
}

#[test]
fn native_differential_prompt_mismatch_is_replay_divergence() {
    let ir = ir_of(SIMPLE_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let bin_path = tmp.path().join("refund_native");
    let produced = build_native(&ir, &bin_path);

    let recorded_trace = tmp.path().join("recorded.jsonl");
    let recorded = run_native_binary(
        &produced,
        &recorded_trace,
        None,
        None,
        None,
        "{\"decide_refund\":true}",
    );
    assert!(recorded.status.success(), "record run should succeed");

    let mut events = read_events_from_path(&recorded_trace).unwrap();
    let prompt_step = events
        .iter()
        .position(|event| matches!(event, TraceEvent::LlmCall { .. }))
        .unwrap();
    events[prompt_step] = match &events[prompt_step] {
        TraceEvent::LlmCall {
            ts_ms,
            run_id,
            model,
            model_version,
            rendered,
            args,
            ..
        } => TraceEvent::LlmCall {
            output_type: None,
            ts_ms: *ts_ms,
            run_id: run_id.clone(),
            prompt: "mutated_prompt".into(),
            model: model.clone(),
            model_version: model_version.clone(),
            rendered: rendered.clone(),
            args: args.clone(),
        sampling: None,
        output_schema: None,
        },
        other => panic!("expected llm call, got {other:?}"),
    };
    let mutated_trace = tmp.path().join("mutated.jsonl");
    write_events_to_path(&mutated_trace, &events).unwrap();

    let replay_trace = tmp.path().join("replayed.jsonl");
    let report_path = tmp.path().join("report.json");
    let replayed = run_native_binary(
        &produced,
        &replay_trace,
        Some(&mutated_trace),
        Some("mock-2"),
        Some(&report_path),
        "{\"decide_refund\":false}",
    );
    assert!(!replayed.status.success(), "prompt mismatch should fail");
    assert!(
        String::from_utf8_lossy(&replayed.stderr).contains("replay divergence at step"),
        "stderr should mention replay divergence: {}",
        String::from_utf8_lossy(&replayed.stderr)
    );
}

/// A native binary runs differential replay over an interpreter
/// recording (native dispatch N5) and reports the swapped model's
/// different answer, as it does over a native recording.
#[tokio::test]
async fn native_differential_replays_an_interpreter_trace() {
    let trace_dir = tempfile::tempdir().unwrap();
    let (interp_result, interpreter_trace) = run_interpreter(trace_dir.path()).await;
    assert_eq!(interp_result, Value::Bool(true));

    let ir = ir_of(SIMPLE_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let bin_path = tmp.path().join("refund_native");
    let produced = build_native(&ir, &bin_path);
    let native_replay_trace = tmp.path().join("native-replay.jsonl");
    let report_path = tmp.path().join("report.json");
    let replayed = run_native_binary(
        &produced,
        &native_replay_trace,
        Some(&interpreter_trace),
        Some("mock-2"),
        Some(&report_path),
        "{\"decide_refund\":false}",
    );
    assert!(
        replayed.status.success(),
        "differential replay of an interpreter recording should succeed: {}",
        String::from_utf8_lossy(&replayed.stderr)
    );
    let report = read_report(&report_path);
    assert_eq!(report.llm_divergences.len(), 1);
    assert_eq!(report.llm_divergences[0].step, llm_result_step(&interpreter_trace, "decide_refund"));
    assert_eq!(report.llm_divergences[0].recorded, json!(true));
    assert_eq!(report.llm_divergences[0].live, json!(false));
}

const SECRET_SRC: &str = r#"
prompt describe_access(service: String) -> String:
    """Describe the access to {service}."""

agent access_bot() -> String:
    return describe_access("billing")
"#;

/// A made-up secret, set in the environment of this test's runs only.
const SECRET_VAR: &str = "CORVID_NATIVE_DIFFERENTIAL_TEST_API_KEY";
const SECRET: &str = "fake-native-differential-secret-456";

fn run_native_with_secret(bin: &Path, trace_path: &Path, replay: Option<(&Path, &Path)>, answer: &str) -> std::process::Output {
    let mut cmd = Command::new(bin);
    cmd.env("CORVID_TRACE_PATH", trace_path)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", json!({ "describe_access": answer }).to_string())
        .env(SECRET_VAR, SECRET);
    if let Some((recorded, report)) = replay {
        cmd.env("CORVID_REPLAY_TRACE_PATH", recorded)
            .env("CORVID_REPLAY_MODEL", "mock-2")
            .env("CORVID_REPLAY_DIFFERENTIAL_REPORT_PATH", report);
    }
    cmd.output().expect("run native binary")
}

/// A live answer that quotes an environment secret is compared with the
/// record, which holds `<redacted>` there, in that same redacted form, and
/// a divergence keeps only the redacted live answer: on the interpreter
/// and in a built binary alike, over the same recording.
#[tokio::test]
async fn a_live_answer_with_a_secret_is_compared_redacted_on_both_engines() {
    let ir = ir_of(SECRET_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let produced = build_native(&ir, &tmp.path().join("access_native"));

    let recorded_trace = tmp.path().join("recorded.jsonl");
    let recorded = run_native_with_secret(&produced, &recorded_trace, None, &format!("use token {SECRET}"));
    assert!(recorded.status.success(), "the recorded run failed");
    let on_disk = std::fs::read_to_string(&recorded_trace).unwrap();
    assert!(on_disk.contains("use token <redacted>"), "the recording holds the answer with the secret replaced");

    for (n, answer, diverges) in [(0, "use token", false), (1, "revoke token", true)] {
        let live = format!("{answer} {SECRET}");
        let report_path = tmp.path().join(format!("report-{n}.json"));
        let replayed =
            run_native_with_secret(&produced, &tmp.path().join(format!("replayed-{n}.jsonl")), Some((&recorded_trace, &report_path)), &live);
        assert!(replayed.status.success(), "the native differential replay failed");
        let written = std::fs::read_to_string(&report_path).unwrap();
        assert!(!written.contains(SECRET), "the native report holds the secret");
        let native = read_report(&report_path);

        std::env::set_var(SECRET_VAR, SECRET);
        let runtime = Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .llm(Arc::new(MockAdapter::new("mock-1").reply("describe_access", json!("unused"))))
            .llm(Arc::new(MockAdapter::new("mock-2").reply("describe_access", json!(live))))
            .default_model("mock-1")
            .differential_replay_from(&recorded_trace, "mock-2")
            .trace_to(&tmp.path().join(format!("interp-{n}")))
            .build();
        let output = run_agent(&ir, entry_name(&ir), vec![], &runtime).await;
        let interpreter = runtime.replay_differential_report().expect("a differential report");
        drop(runtime);
        std::env::remove_var(SECRET_VAR);
        assert!(output.is_ok(), "the interpreter's differential replay failed");
        assert!(!format!("{interpreter:?}").contains(SECRET), "the interpreter's report holds the secret");

        if diverges {
            assert_eq!(native.llm_divergences.len(), 1, "the different answer is reported");
            assert_eq!(native.llm_divergences[0].recorded, json!("use token <redacted>"));
            assert_eq!(native.llm_divergences[0].live, json!("revoke token <redacted>"));
        } else {
            assert!(native.is_empty(), "the same answer, quoting the secret, was reported as diverging");
        }
        assert_eq!(interpreter.llm_divergences, native.llm_divergences, "the two engines report differently");
        assert_eq!(interpreter.is_empty(), native.is_empty(), "the two engines report differently");
    }
}

/// Built for tests: these programs are started with test switches set.
fn build_native_to_disk(
    ir: &corvid_ir::IrFile,
    module_name: &str,
    bin_path: &std::path::Path,
    extra_tool_libs: &[&std::path::Path],
) -> Result<std::path::PathBuf, corvid_codegen_cl::CodegenError> {
    corvid_codegen_cl::build_native_to_disk_with(ir, module_name, bin_path, extra_tool_libs, corvid_codegen_cl::BuiltFor::for_tests())
}
