//! `try ... else failure -> ...` on the interpreter (failure values FV-1):
//! the fallback reads which kind of outage it answers, the call that
//! failed and the runtime's message with every secret replaced, and a
//! replay reads the same failure.

use super::*;

const PROGRAM: &str = "\
tool flaky() -> Int
tool wrong_shape() -> Int
tool slow() -> Int

agent kind_name(failure: Failure) -> String:
    return match failure.kind:
        Tool -> \"Tool\"
        Model -> \"Model\"
        Database -> \"Database\"
        Timeout -> \"Timeout\"
        Unusable -> \"Unusable\"

agent describe(failure: Failure) -> String:
    return kind_name(failure) + \"|\" + failure.call + \"|\" + failure.message

agent failing() -> String:
    return try flaky().to_string() else failure -> describe(failure)

agent unusable() -> String:
    return try wrong_shape().to_string() else failure -> describe(failure)

agent too_slow() -> String:
    return try slow().to_string() timeout 50 else failure -> describe(failure)

agent through_an_agent() -> String:
    return try failing_inside() else failure -> describe(failure)

agent failing_inside() -> String:
    return flaky().to_string()

agent retried() -> String:
    return try flaky().to_string() on error retry 2 times backoff linear 0 else failure -> describe(failure)
";

fn builder() -> corvid_runtime::RuntimeBuilder {
    Runtime::builder()
        .tool("flaky", |_| async move {
            Err(RuntimeError::ToolFailed { tool: "flaky".into(), message: "connection reset".into() })
        })
        .tool("wrong_shape", |_| async move { Ok(json!("not a number")) })
        .tool("slow", |_| async move {
            tokio::time::sleep(std::time::Duration::from_millis(5_000)).await;
            Ok(json!(1))
        })
}

async fn described(agent: &str, runtime: &Runtime) -> String {
    let ir = ir_of(PROGRAM);
    match run_agent(&ir, agent, vec![], runtime).await.expect("the fallback answers") {
        Value::String(text) => text.to_string(),
        other => panic!("expected text, got {other:?}"),
    }
}

#[tokio::test]
async fn a_failing_tool_is_a_tool_failure_naming_the_tool() {
    let rt = builder().build();
    assert_eq!(described("failing", &rt).await, "Tool|flaky|tool `flaky` failed: connection reset");
}

#[tokio::test]
async fn a_reply_that_does_not_fit_is_unusable() {
    let rt = builder().build();
    let text = described("unusable", &rt).await;
    assert!(text.starts_with("Unusable|wrong_shape|"), "got {text}");
}

#[tokio::test]
async fn a_timeout_names_the_call_it_was_waiting_on() {
    let rt = builder().build();
    assert_eq!(described("too_slow", &rt).await, "Timeout|slow|timed out after 50ms");
}

#[tokio::test]
async fn a_failure_keeps_its_call_through_an_agent_and_every_retry() {
    let rt = builder().build();
    assert_eq!(described("through_an_agent", &rt).await, "Tool|flaky|tool `flaky` failed: connection reset");
    assert_eq!(described("retried", &rt).await, "Tool|flaky|tool `flaky` failed: connection reset");
}

#[tokio::test]
async fn the_message_holds_no_secret_a_trace_would_redact() {
    let mut secrets = corvid_runtime::RedactionSet::empty();
    secrets.add("sk_live_1234");
    let rt = Runtime::builder()
        .tool("flaky", |_| async move {
            Err(RuntimeError::ToolFailed { tool: "flaky".into(), message: "key sk_live_1234 was refused".into() })
        })
        .tracer(corvid_runtime::tracing::Tracer::null().with_redaction(secrets))
        .build();
    assert_eq!(described("failing", &rt).await, "Tool|flaky|tool `flaky` failed: key <redacted> was refused");
}

#[tokio::test]
async fn a_replay_reads_the_same_failure() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("failure.jsonl");
    let recorded = {
        let rt = builder()
            .tracer(corvid_runtime::tracing::Tracer::open_path(&trace_path, "r-failure"))
            .build();
        described("failing", &rt).await
    };
    // No tool is registered: the replay serves the recorded failure with
    // its kind and call, so the fallback reads the same `Failure`.
    let replay = Runtime::builder().replay_from(&trace_path).build();
    assert_eq!(described("failing", &replay).await, recorded);
}

#[test]
fn a_failure_is_recorded_with_its_kind_and_call() {
    use corvid_ast::FailureKind;
    let outage = RuntimeError::DatabaseFailed { database: "board".into(), message: "connection refused".into() };
    let replayed = corvid_runtime::replay::replayed_failure(&corvid_runtime::replay::recorded_failure(&outage)).unwrap();
    assert_eq!(replayed.outage_kind(), Some(FailureKind::Database));
    assert_eq!(replayed.failed_call().as_deref(), Some("board"));

    // A trace written before outages recorded their kind replays a caught
    // outage as a `Tool` failure.
    let old = json!({
        corvid_runtime::replay::CORVID_TOOL_ERROR_KEY: "tool `x` failed: reset",
        corvid_runtime::replay::CORVID_OUTAGE_KEY: true,
    });
    assert_eq!(corvid_runtime::replay::replayed_failure(&old).unwrap().outage_kind(), Some(FailureKind::Tool));
}
