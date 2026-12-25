//! Differential replay keeps an environment secret out of the comparison
//! and out of every divergence it reports.
//!
//! Every trace replaces an environment secret with `<redacted>`. A live
//! model answer that quotes the secret is compared with that record in
//! the same redacted form, so it is not reported as diverging, and a live
//! answer that does diverge is kept, written and printed with the secret
//! replaced.

use std::path::Path;
use std::sync::{Arc, Mutex};

use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_runtime::{llm::mock::MockAdapter, ProgrammaticApprover, ReplaySource, Runtime, TraceEvent};
use corvid_syntax::{lex, parse_file};
use corvid_trace_schema::{write_events_to_path, SCHEMA_VERSION};
use corvid_types::typecheck;
use corvid_vm::{run_agent, Value};
use serde_json::json;

/// A made-up secret, set in this test binary's own environment.
const SECRET_VAR: &str = "CORVID_DIFFERENTIAL_REPLAY_TEST_API_KEY";
const SECRET: &str = "fake-differential-secret-789";

const SRC: &str = r#"
prompt describe_access(service: String) -> String:
    """Describe the access to {service}."""

agent access_bot() -> String:
    return describe_access("billing")
"#;

/// The tests that set the variable take turns, so one never removes it
/// while another reads it.
static TURN: Mutex<()> = Mutex::new(());

fn with_secret_set<T>(body: impl FnOnce() -> T) -> T {
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    std::env::set_var(SECRET_VAR, SECRET);
    let outcome = body();
    std::env::remove_var(SECRET_VAR);
    outcome
}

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

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
}

/// Records one run whose model answer quotes the secret, and returns the
/// trace's path. The trace holds `<redacted>` in the secret's place.
fn record(trace_dir: &Path) -> std::path::PathBuf {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(
            MockAdapter::new("mock-1").reply("describe_access", json!(format!("use token {SECRET}"))),
        ))
        .default_model("mock-1")
        .trace_to(trace_dir)
        .build();
    block_on(run_agent(&ir_of(SRC), "access_bot", vec![], &runtime)).expect("recorded run");
    let path = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.contains("use token <redacted>"), "the trace holds the answer with the secret replaced");
    assert!(!on_disk.contains(SECRET), "the recorded trace holds the secret");
    path
}

/// Replays `trace` against a live `mock-2` that answers `live_answer`.
fn replay_differential(trace: &Path, replay_dir: &Path, live_answer: String) -> Runtime {
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply("describe_access", json!("unused"))))
        .llm(Arc::new(MockAdapter::new("mock-2").reply("describe_access", json!(live_answer))))
        .default_model("mock-1")
        .differential_replay_from(trace, "mock-2")
        .trace_to(replay_dir)
        .build();
    let output = block_on(run_agent(&ir_of(SRC), "access_bot", vec![], &runtime)).expect("differential replay");
    // The program itself receives the live answer as it came.
    assert_eq!(output, Value::String(live_answer.into()));
    runtime
}

/// A live answer that quotes the secret where the record holds
/// `<redacted>` is the same answer, so nothing is reported.
#[test]
fn a_live_answer_quoting_the_secret_matches_its_redacted_record() {
    with_secret_set(|| {
        let dir = tempfile::tempdir().unwrap();
        let trace = record(&dir.path().join("recorded"));
        let replay = replay_differential(&trace, &dir.path().join("replayed"), format!("use token {SECRET}"));
        let report = replay.replay_differential_report().expect("a differential report");
        assert!(report.llm_divergences.is_empty(), "the same answer was reported as diverging");
        assert!(report.run_completion_divergence.is_none(), "the same result was reported as diverging");
        assert!(report.is_empty(), "the replay reported a divergence");
    });
}

/// A live answer that does differ is reported, and the live value is
/// kept, written as JSON and printed with the secret replaced.
#[test]
fn a_diverging_live_answer_is_reported_without_the_secret() {
    with_secret_set(|| {
        let dir = tempfile::tempdir().unwrap();
        let trace = record(&dir.path().join("recorded"));
        let replay = replay_differential(&trace, &dir.path().join("replayed"), format!("revoke token {SECRET}"));
        let report = replay.replay_differential_report().expect("a differential report");
        assert_eq!(report.llm_divergences.len(), 1, "one diverging answer");
        let divergence = &report.llm_divergences[0];
        assert_eq!(divergence.recorded, json!("use token <redacted>"));
        assert_eq!(divergence.live, json!("revoke token <redacted>"));

        // What `corvid replay` and `corvid test --from-traces` print, and
        // the JSON a built program or the shadow daemon writes.
        let printed = format!("{report:?}");
        assert!(!printed.contains(SECRET), "the printed report holds the secret");
        let written = dir.path().join("report.json");
        replay.write_replay_differential_report(&written).unwrap();
        let written = std::fs::read_to_string(&written).unwrap();
        assert!(written.contains("revoke token <redacted>"), "the written report keeps the redacted live answer");
        assert!(!written.contains(SECRET), "the written report holds the secret");
    });
}

/// A local model's live outputs are compared and kept the same way.
#[test]
fn a_local_model_output_is_compared_and_kept_without_the_secret() {
    with_secret_set(|| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trace.jsonl");
        let run = || "run".to_string();
        write_events_to_path(
            &path,
            &[
                TraceEvent::SchemaHeader {
                    version: SCHEMA_VERSION,
                    writer: corvid_trace_schema::WRITER_INTERPRETER.into(),
                    commit_sha: None,
                    source_path: None,
                    tzdb_version: None,
                    ts_ms: 0,
                    run_id: run(),
                },
                TraceEvent::SeedRead { ts_ms: 0, run_id: run(), purpose: "rollout_default_seed".into(), value: 1 },
                TraceEvent::RunStarted { ts_ms: 0, run_id: run(), agent: "main".into(), args: vec![] },
                TraceEvent::RunCompleted { ts_ms: 0, run_id: run(), ok: true, result: None, error: None },
            ],
        )
        .unwrap();
        let replay = ReplaySource::from_path_with_model(&path, "mock-2").unwrap();
        replay.compare_model_outputs(3, "decoder", vec![json!("key <redacted>")], vec![json!(format!("key {SECRET}"))]);
        assert!(replay.differential_report().unwrap().model_divergences.is_empty(), "the same output was reported as diverging");

        replay.compare_model_outputs(3, "decoder", vec![json!("key <redacted>")], vec![json!(format!("other {SECRET}"))]);
        let report = replay.differential_report().unwrap();
        assert_eq!(report.model_divergences.len(), 1, "one diverging output");
        assert_eq!(report.model_divergences[0].live, vec![json!("other <redacted>")]);
        assert!(!format!("{report:?}").contains(SECRET), "the report holds the secret");
    });
}
