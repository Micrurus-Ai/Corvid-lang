//! A run that stops is recorded with the words it stopped with, not with
//! the byte offsets of where in the source it stopped: those move with
//! every edit, and a built program, which says the same words, does not
//! carry them. A trace written before, which has them, still replays after
//! the source has moved.

use super::*;

const STOPS: &str = "\
agent divide(zero: Int) -> Int:
    return 10 / zero

agent counts(zero: Int) -> Stream<Int>:
    yield 1
    yield 10 / zero
";

/// The same program with a line before its agents: every byte offset in
/// it has moved.
fn moved() -> String {
    format!("agent first() -> Int:\n    return 1\n\n{STOPS}")
}

/// The error the trace at `trace` ends its run with.
fn recorded_end(trace: &std::path::Path) -> Option<String> {
    let events = corvid_trace_schema::read_events_from_path(trace).unwrap();
    match events.last() {
        Some(TraceEvent::RunCompleted { ok: false, error, .. }) => error.clone(),
        other => panic!("the run ends failed last: {other:?}"),
    }
}

/// A run of `agent` with argument 0, recorded to a trace in `dir`, and the
/// trace's path.
async fn record(dir: &std::path::Path, agent: &str) -> std::path::PathBuf {
    let ir = ir_of(STOPS);
    let trace = dir.join(format!("{agent}.jsonl"));
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tracer(corvid_runtime::tracing::Tracer::open_path(&trace, "r-stops"))
        .build();
    let ran = run_agent(&ir, agent, vec![Value::Int(0)], &rt).await;
    if let Ok(stream) = ran {
        collect_stream(stream).await.expect_err("the stream stops");
    }
    drop(rt);
    trace
}

/// The trace at `trace` as an earlier release wrote it: its run's error
/// with the place it stopped at before its words.
fn as_written_before(trace: &std::path::Path, place: &str) {
    let lines: Vec<String> = std::fs::read_to_string(trace)
        .unwrap()
        .lines()
        .map(|line| {
            let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
            if event["kind"] == "run_completed" {
                let words = event["error"].as_str().unwrap().to_string();
                event["error"] = json!(format!("{place} {words}"));
            }
            event.to_string()
        })
        .collect();
    std::fs::write(trace, lines.join("\n") + "\n").unwrap();
}

#[tokio::test]
async fn a_stopped_run_is_recorded_with_the_words_it_stopped_with() {
    let dir = tempfile::tempdir().unwrap();
    let divided = record(dir.path(), "divide").await;
    let streamed = record(dir.path(), "counts").await;
    let stopped = run_agent(&ir_of(STOPS), "divide", vec![Value::Int(0)], &empty_runtime()).await.expect_err("stops");
    assert_eq!(recorded_end(&divided).as_deref(), Some(stopped.kind.to_string().as_str()));
    assert!(!stopped.kind.to_string().starts_with('['), "{stopped}");
    // The place is still said where the run stops.
    assert!(stopped.to_string().starts_with('['), "{stopped}");
    // A stream that stops ends its run with its words alike.
    assert_eq!(recorded_end(&streamed), recorded_end(&divided));
}

#[tokio::test]
async fn a_stopped_run_recorded_with_its_place_replays_after_the_source_moved() {
    let dir = tempfile::tempdir().unwrap();
    let ir = ir_of(&moved());
    for agent in ["divide", "counts"] {
        let trace = record(dir.path(), agent).await;
        as_written_before(&trace, "[29..38]");
        let replay = Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .replay_from(&trace)
            .build();
        let replayed = match run_agent(&ir, agent, vec![Value::Int(0)], &replay).await {
            Ok(stream) => collect_stream(stream).await.expect_err("the stream stops"),
            Err(stopped) => stopped,
        };
        assert!(
            matches!(replayed.kind, InterpErrorKind::Arithmetic(_)),
            "{agent}: the replay stops as the run did, not at a difference from its record: {replayed}"
        );
    }
}
