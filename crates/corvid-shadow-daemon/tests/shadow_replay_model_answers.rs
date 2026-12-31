//! A shadow replay asks the models `corvid run` asks: the project's
//! recorded answers when its `answers` line chose them, then the
//! providers. The test stand-in answers only when `CORVID_TEST_MOCK_LLM=1`
//! asks for it. Before, the daemon registered the stand-in first and
//! always, so every differential shadow replay was answered by it and
//! never by the model it named.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::{ProgrammaticApprover, Runtime};
use corvid_shadow_daemon::{InterpreterShadowExecutor, ShadowExecutionMode, ShadowReplayExecutor};
use serde_json::json;

const SRC: &str = r#"
prompt decide_refund(amount: Int) -> Bool:
    """Should we refund {amount}?"""

agent refund_bot() -> Bool:
    return decide_refund(42)
"#;

/// A project whose `corvid.toml` says `answers = "<answers>"`.
fn project(dir: &Path, answers: &str) -> PathBuf {
    let source_path = dir.join("refund_bot.cor");
    std::fs::write(&source_path, SRC).unwrap();
    std::fs::write(dir.join("corvid.toml"), format!("[models]\nanswers = \"{answers}\"\n")).unwrap();
    source_path
}

/// A trace of the agent run the way `corvid run` makes it in the project
/// at `source_path`, from its recordings.
async fn record_trace(source_path: &Path, trace_dir: &Path) -> PathBuf {
    std::fs::create_dir_all(trace_dir).unwrap();
    let recorded_answers =
        corvid_driver::load_recorded_answers(source_path).expect("the answers line reads");
    assert!(recorded_answers.is_some(), "the project answers from recordings");
    let runtime = corvid_driver::apply_model_wiring(
        Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .trace_to(trace_dir),
        recorded_answers,
        &corvid_runtime::test_switches::Honoured::none(),
    )
    .build();
    let ir = compile_to_ir(SRC).expect("source compiles");
    run_ir_with_runtime(&ir, Some("refund_bot"), vec![], &runtime)
        .await
        .expect("the recorded run succeeds");
    drop(runtime);
    std::fs::read_dir(trace_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|e| e.to_str()) == Some("jsonl"))
        .expect("the run wrote a trace")
}

#[tokio::test]
async fn a_differential_shadow_replay_is_answered_by_the_projects_recorded_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let source_path = project(tmp.path(), "recorded");
    let answers = tmp.path().join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    let answer_file = answers.join("decide_refund.jsonl");
    std::fs::write(&answer_file, "{\"asked\": \"Should we refund 42?\", \"answer\": true}\n").unwrap();
    let trace_path = record_trace(&source_path, &tmp.path().join("traces")).await;
    // The recording changes after the run, so the shadow replay's answer
    // can only have come from it.
    std::fs::write(&answer_file, "{\"asked\": \"Should we refund 42?\", \"answer\": false}\n").unwrap();

    let executor = InterpreterShadowExecutor::from_program_path(&source_path).expect("the daemon starts");
    let outcome = executor
        .execute(
            &trace_path,
            ShadowExecutionMode::Differential { model: "a-model-nobody-configured".into() },
        )
        .await
        .expect("the shadow replay runs");

    assert!(outcome.ok, "shadow replay errored: {:?}", outcome.error);
    assert_eq!(outcome.recorded_output, Some(json!(true)));
    assert_eq!(
        outcome.shadow_output,
        Some(json!(false)),
        "the project's recorded answer should answer the shadow replay"
    );
    let report = outcome.differential_report.as_ref().expect("a differential report");
    assert_eq!(report.llm_divergences.len(), 1, "{:?}", report.llm_divergences);
    assert_eq!(report.llm_divergences[0].live, json!(false));
}

#[test]
fn a_shadow_daemon_whose_answers_line_cannot_be_read_does_not_start() {
    let tmp = tempfile::tempdir().unwrap();
    let source_path = project(tmp.path(), "sometimes");

    let refused = match InterpreterShadowExecutor::from_program_path(&source_path) {
        Ok(_) => panic!("a daemon with an unreadable answers line should not start"),
        Err(err) => err.to_string(),
    };
    assert!(refused.contains("answers = \"sometimes\""), "{refused}");
    assert!(refused.contains("\"recorded\"") && refused.contains("\"live\""), "{refused}");
}
