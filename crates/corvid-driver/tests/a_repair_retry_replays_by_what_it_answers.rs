//! A `with repair N` retry is replayed by what it answers: the prompt's
//! text and the reply that was refused, not the words that said why. A
//! trace recorded on an earlier release, whose retry told the refusal in
//! other words, replays on this one, on the interpreter and as a built
//! program. A change to any prompt's text still stops the replay.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::llm::mock::EnvVarMockAdapter;
use corvid_runtime::Runtime;
use corvid_trace_schema::{read_events_from_path, write_events_to_path, TraceEvent};

const PROGRAM: &str = "type Person:\n    name: String\n    age: Int where between(0, 150)\n\n\
                       prompt guess(text: String) -> Person:\n    with repair 1\n    \"\"\"Who is {text}\"\"\"\n\n\
                       agent main() -> String:\n    return guess(\"the oldest\").name\n";

/// What this release tells a model about the refused reply.
const TODAYS_WORDS: &str = "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)";
/// What releases before #1311 told it.
const EARLIER_WORDS: &str = "at `age`: expected a number between 0 and 150, found 969";

fn replies() -> (serde_json::Value, serde_json::Value) {
    (serde_json::json!({ "name": "Ana", "age": 969 }), serde_json::json!({ "name": "Ana", "age": 96 }))
}

/// Rewrite the trace at `path`, changing each recorded prompt text with
/// `change`; how many texts it changed.
fn rewrite_rendered(path: &Path, change: impl Fn(usize, &str) -> Option<String>) -> usize {
    let mut events = read_events_from_path(path).unwrap();
    let mut changed = 0;
    let mut index = 0;
    for event in &mut events {
        if let TraceEvent::LlmCall { rendered: Some(rendered), .. } = event {
            if let Some(new) = change(index, rendered) {
                *rendered = new;
                changed += 1;
            }
            index += 1;
        }
    }
    write_events_to_path(path, &events).unwrap();
    changed
}

/// The retry recorded in an earlier release's words.
fn in_earlier_words(_index: usize, rendered: &str) -> Option<String> {
    rendered.contains(TODAYS_WORDS).then(|| rendered.replace(TODAYS_WORDS, EARLIER_WORDS))
}

/// The first call's prompt text changed, as if the program asked another
/// question.
fn another_question(index: usize, rendered: &str) -> Option<String> {
    (index == 0).then(|| rendered.replace("the oldest", "the youngest"))
}

fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    (dir, source)
}

/// The model's answers: a reply the rule refuses, then one it keeps.
fn replies_json() -> String {
    let (refused, kept) = replies();
    serde_json::json!({ "guess": [refused, kept] }).to_string()
}

fn mock_runtime() -> corvid_runtime::RuntimeBuilder {
    // Both tests in this file set the same answers.
    std::env::set_var("CORVID_TEST_MOCK_LLM_REPLIES", replies_json());
    Runtime::builder().llm(Arc::new(EnvVarMockAdapter::from_env())).default_model("mock-1")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_retry_recorded_in_earlier_words_replays_on_the_interpreter() {
    let (dir, source) = project();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("program compiles");
    let runtime = mock_runtime().trace_to(&dir.path().join("traces")).build();
    let recorded = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the repair succeeds");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    assert!(matches!(&recorded, corvid_driver::Value::String(name) if &**name == "Ana"), "{recorded:?}");

    let earlier = dir.path().join("earlier.jsonl");
    std::fs::copy(&trace, &earlier).unwrap();
    assert_eq!(rewrite_rendered(&earlier, in_earlier_words), 1, "the trace records one retry in today's words");
    let replay = mock_runtime().replay_from(&earlier).build();
    let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("a retry in earlier words replays");
    assert_eq!(replayed.to_string(), recorded.to_string());

    let changed = dir.path().join("changed.jsonl");
    std::fs::copy(&trace, &changed).unwrap();
    assert_eq!(rewrite_rendered(&changed, another_question), 1);
    let replay = mock_runtime().replay_from(&changed).build();
    let error = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect_err("a changed prompt text diverges");
    assert!(error.to_string().contains("diverge"), "{error}");
}

#[test]
fn a_retry_recorded_in_earlier_words_replays_as_a_built_program() {
    let (dir, source) = project();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, PROGRAM, &ir, None).expect("native build").path;
    let run = |trace: &Path, replay: Option<&Path>| {
        let mut command = Command::new(&binary);
        command
            .env("CORVID_TRACE_PATH", trace)
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", replies_json());
        if let Some(replay) = replay {
            command.env("CORVID_REPLAY_TRACE_PATH", replay);
        }
        command.output().unwrap()
    };

    let trace = dir.path().join("native.jsonl");
    let output = run(&trace, None);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "Ana");

    let earlier = dir.path().join("earlier.jsonl");
    std::fs::copy(&trace, &earlier).unwrap();
    assert_eq!(rewrite_rendered(&earlier, in_earlier_words), 1, "the trace records one retry in today's words");
    let replayed = run(&dir.path().join("replayed.jsonl"), Some(&earlier));
    assert!(replayed.status.success(), "a retry in earlier words replays: {}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), "Ana");

    let changed = dir.path().join("changed.jsonl");
    std::fs::copy(&trace, &changed).unwrap();
    assert_eq!(rewrite_rendered(&changed, another_question), 1);
    let diverged = run(&dir.path().join("diverged.jsonl"), Some(&changed));
    let stderr = String::from_utf8_lossy(&diverged.stderr);
    assert!(!diverged.status.success(), "a changed prompt text diverges");
    assert!(stderr.contains("diverge"), "{stderr}");
}
