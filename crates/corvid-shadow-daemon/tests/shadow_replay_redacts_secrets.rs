//! A shadow replay never writes a secret. The values of the environment's
//! `*_KEY`, `*_TOKEN`, `*_SECRET` and `*_PASSWORD` variables are replaced
//! in the interpreter tier's shadow trace, as `corvid run` replaces them,
//! and in every alert the daemon writes or sends. Before, the shadow
//! trace was opened with no redaction and an alert quoted the error and
//! the outputs as they were.
//!
//! The secret here is a made-up value set in this test's own environment.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::{MockAdapter, ProgrammaticApprover, RedactionSet, Runtime, Tracer};
use corvid_shadow_daemon::config::{
    AlertsConfig, DaemonConfig, DaemonSection, EnrollmentConfig, ExportConfig, SubscribeConfig,
};
use corvid_shadow_daemon::alerts::MemoryAlertSink;
use corvid_shadow_daemon::subscribe::TraceSubscription;
use corvid_shadow_daemon::{
    InterpreterShadowExecutor, ShadowDaemon, ShadowExecutionMode,
    ShadowReplayExecutor,
};
use serde_json::json;

mod common;

const SECRET_VAR: &str = "EXAMPLE_API_KEY";
const SECRET: &str = "fake-secret-value-123";

fn set_fake_secret() {
    std::env::set_var(SECRET_VAR, SECRET);
}

const SRC: &str = r#"
prompt deliver(token: String) -> String:
    """Send the request with {token}"""

agent send(token: String) -> String:
    return deliver(token)
"#;

/// A recording of `send` given the secret, made where nothing marked it as
/// one, so the recorded trace carries it as it was given.
async fn record_trace_carrying_the_secret(trace_dir: &Path) -> PathBuf {
    std::fs::create_dir_all(trace_dir).unwrap();
    let tracer = Tracer::open(trace_dir, corvid_runtime::fresh_run_id())
        .with_redaction(RedactionSet::empty());
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply("deliver", json!("sent"))))
        .default_model("mock-1")
        .tracer(tracer)
        .build();
    let ir = compile_to_ir(SRC).expect("source compiles");
    run_ir_with_runtime(&ir, Some("send"), vec![corvid_vm::Value::String(SECRET.into())], &runtime)
        .await
        .expect("the recorded run succeeds");
    drop(runtime);
    let trace = std::fs::read_dir(trace_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|e| e.to_str()) == Some("jsonl"))
        .expect("the run wrote a trace");
    assert!(
        std::fs::read_to_string(&trace).unwrap().contains(SECRET),
        "the recording should carry the secret for this test to mean anything"
    );
    trace
}

#[tokio::test]
async fn an_interpreter_shadow_replay_writes_no_secret_into_its_trace() {
    set_fake_secret();
    let tmp = tempfile::tempdir().unwrap();
    let source_path = tmp.path().join("send.cor");
    std::fs::write(&source_path, SRC).unwrap();
    let trace_path = record_trace_carrying_the_secret(&tmp.path().join("traces")).await;

    let executor =
        InterpreterShadowExecutor::from_program_path(&source_path).expect("the daemon starts");
    let outcome = executor
        .execute(&trace_path, ShadowExecutionMode::Replay)
        .await
        .expect("the shadow replay runs");
    assert!(outcome.ok, "shadow replay errored: {:?}", outcome.error);

    let shadow_trace = std::fs::read_to_string(&outcome.shadow_trace_path).unwrap();
    assert!(
        shadow_trace.contains("deliver"),
        "the shadow trace should record the prompt call: {shadow_trace}"
    );
    assert!(
        !shadow_trace.contains(SECRET),
        "the shadow trace wrote the secret: {shadow_trace}"
    );
    assert!(
        shadow_trace.contains(corvid_runtime::secret_arguments::REDACTED_SECRET),
        "the shadow trace should show where the secret was: {shadow_trace}"
    );
}

/// Hands the daemon one trace path, then ends.
struct OneTrace(Option<PathBuf>);

#[async_trait]
impl TraceSubscription for OneTrace {
    async fn next(&mut self) -> Option<PathBuf> {
        self.0.take()
    }
}

fn config(dir: &Path) -> DaemonConfig {
    DaemonConfig {
        daemon: DaemonSection {
            trace_dir: dir.join("trace"),
            ir_path: dir.join("program.cor"),
            execution_tier: "interpreter".into(),
            max_concurrent_replays: 1,
            alert_log: dir.join("alerts.jsonl"),
        },
        subscribe: SubscribeConfig::default(),
        alerts: AlertsConfig::default(),
        enrollment: EnrollmentConfig::default(),
        exports: ExportConfig::default(),
    }
}

/// Run the daemon over one trace with `executor`; the alerts it sent and
/// the alert log it wrote.
async fn run_daemon(dir: &Path, executor: common::FakeExecutor, trace: &Path) -> (String, String) {
    let sink = Arc::new(MemoryAlertSink::new());
    let daemon = ShadowDaemon::new(
        config(dir),
        Arc::new(executor),
        Box::new(OneTrace(Some(trace.to_path_buf()))),
        sink.clone(),
        Vec::new(),
    );
    daemon.run().await;
    let sent = serde_json::to_string(&sink.alerts()).unwrap();
    let log = std::fs::read_to_string(dir.join("alerts.jsonl")).unwrap_or_default();
    assert!(!sink.alerts().is_empty(), "the daemon should have sent an alert");
    (sent, log)
}

#[tokio::test]
async fn a_runtime_error_quoting_a_secret_is_redacted_in_the_alert() {
    set_fake_secret();
    let tmp = tempfile::tempdir().unwrap();
    let trace = tmp.path().join("run.jsonl");
    let executor = common::FakeExecutor::default();
    executor.set_err(&trace, "replay", &format!("the request with {SECRET} was refused"));

    let (sent, log) = run_daemon(tmp.path(), executor, &trace).await;
    for written in [&sent, &log] {
        assert!(!written.contains(SECRET), "the alert carried the secret: {written}");
        assert!(written.contains("was refused"), "the alert should keep the error: {written}");
    }
}

#[tokio::test]
async fn an_alert_quoting_an_output_that_holds_a_secret_is_redacted() {
    set_fake_secret();
    let tmp = tempfile::tempdir().unwrap();
    let trace = tmp.path().join("run.jsonl");
    let executor = common::FakeExecutor::default();
    let mut outcome = common::outcome("refund_bot");
    outcome.trace_path = trace.clone();
    outcome.metadata.replayable = true;
    outcome.recorded_output = Some(json!("sent"));
    outcome.shadow_output = Some(json!(format!("sent with {SECRET}")));
    executor.set_ok(&trace, "replay", outcome);

    let (sent, log) = run_daemon(tmp.path(), executor, &trace).await;
    for written in [&sent, &log] {
        assert!(!written.contains(SECRET), "the alert carried the secret: {written}");
    }
}
