//! A recorded model call says which type its prompt's reply was asked
//! for, and replay compares it. A recording of `classify` returning
//! `Category`, replayed against a program whose `classify` now returns
//! `Priority`, stops with a divergence that names the prompt and both
//! types, on the interpreter and as a built program. The same program
//! replays as before, and so does a trace written before the type was
//! recorded.
//!
//! A record's schema carries no name, so the call records the type's name
//! beside it: `extract` recorded returning `Invoice` and now returning
//! `Order` is told by both names. A record renamed with the same fields is
//! asked the same thing, and replays.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::llm::mock::EnvVarMockAdapter;
use corvid_runtime::Runtime;
use corvid_trace_schema::{read_events_from_path, write_events_to_path, TraceEvent};

const RECORDED: &str = "choice Category:\n    Bug\n    Feature\n\n\
                        prompt classify(report: String) -> Category:\n    \"\"\"Which kind of report is {report}\"\"\"\n\n\
                        agent main() -> String:\n    kind = classify(\"the login page is blank\")\n    return match kind:\n        Bug -> \"bug\"\n        Feature -> \"feature\"\n";

/// The same program, with `classify` now returning another type. Its
/// prompt text and argument are the recorded ones.
const CHANGED: &str = "choice Priority:\n    Low\n    High\n\n\
                       prompt classify(report: String) -> Priority:\n    \"\"\"Which kind of report is {report}\"\"\"\n\n\
                       agent main() -> String:\n    kind = classify(\"the login page is blank\")\n    return match kind:\n        Low -> \"low\"\n        High -> \"high\"\n";

/// A prompt returning a record, then the same prompt returning another
/// record, then a record with the recorded one's fields under a new name.
const RECORDED_RECORD: &str = "type Invoice:\n    number: String\n\n\
                               prompt extract(text: String) -> Invoice:\n    \"\"\"Read the document {text}\"\"\"\n\n\
                               agent main() -> String:\n    found = extract(\"invoice 7\")\n    return found.number\n";
const CHANGED_RECORD: &str = "type Order:\n    total: String\n\n\
                              prompt extract(text: String) -> Order:\n    \"\"\"Read the document {text}\"\"\"\n\n\
                              agent main() -> String:\n    found = extract(\"invoice 7\")\n    return found.total\n";
const RENAMED_RECORD: &str = "type Bill:\n    number: String\n\n\
                              prompt extract(text: String) -> Bill:\n    \"\"\"Read the document {text}\"\"\"\n\n\
                              agent main() -> String:\n    found = extract(\"invoice 7\")\n    return found.number\n";

fn replies_json() -> String {
    serde_json::json!({ "classify": ["Bug"], "extract": [{"number": "7"}] }).to_string()
}

/// The names the trace at `path` recorded for its calls' reply types.
fn recorded_type_names(path: &Path) -> Vec<Option<String>> {
    read_events_from_path(path)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::LlmCall { output_type, .. } => Some(output_type),
            _ => None,
        })
        .collect()
}

fn assert_names_the_record_change(said: &str) {
    assert!(
        said.contains("prompt `extract` returns `Order`, and the trace recorded it returning `Invoice`: its return type changed since the recording"),
        "{said}"
    );
}

fn project(program: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    (dir, source)
}

fn mock_runtime() -> corvid_runtime::RuntimeBuilder {
    // Both tests in this file set the same answers.
    std::env::set_var("CORVID_TEST_MOCK_LLM_REPLIES", replies_json());
    Runtime::builder().llm(Arc::new(EnvVarMockAdapter::from_env())).default_model("mock-1")
}

/// The reply types the trace at `path` recorded for its model calls.
fn recorded_reply_types(path: &Path) -> Vec<Option<serde_json::Value>> {
    read_events_from_path(path)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::LlmCall { output_schema, .. } => Some(output_schema),
            _ => None,
        })
        .collect()
}

/// A copy of the trace at `path` as a release before this one wrote it,
/// with no reply type on its model calls.
fn as_written_before(path: &Path, to: &Path) {
    let mut events = read_events_from_path(path).unwrap();
    for event in &mut events {
        if let TraceEvent::LlmCall { output_schema, output_type, .. } = event {
            *output_schema = None;
            *output_type = None;
        }
    }
    write_events_to_path(to, &events).unwrap();
    let written = std::fs::read_to_string(to).unwrap();
    assert!(!written.contains("output_schema") && !written.contains("output_type"), "the earlier trace records no reply type");
}

/// A copy of the trace at `path` as the release before names were
/// recorded wrote it: the reply's schema, and no name.
fn as_written_before_names(path: &Path, to: &Path) {
    let mut events = read_events_from_path(path).unwrap();
    for event in &mut events {
        if let TraceEvent::LlmCall { output_type, .. } = event {
            *output_type = None;
        }
    }
    write_events_to_path(to, &events).unwrap();
    let written = std::fs::read_to_string(to).unwrap();
    assert!(written.contains("output_schema") && !written.contains("output_type"), "the earlier trace records a schema and no name");
}

/// The trace records `classify` asked for a `Category`.
fn assert_records_category(path: &Path) {
    let types = recorded_reply_types(path);
    assert_eq!(types.len(), 1, "one model call: {types:?}");
    let schema = types[0].as_ref().expect("the model call records its reply type");
    assert_eq!(corvid_public_json::schema::sum_type_name(schema), Some("Category"), "{schema}");
    assert_eq!(recorded_type_names(path), vec![Some("Category".to_string())]);
}

fn assert_names_the_change(said: &str) {
    assert!(
        said.contains("prompt `classify` returns `Priority`, and the trace recorded it returning `Category`: its return type changed since the recording"),
        "{said}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_return_type_diverges_on_the_interpreter() {
    let (dir, source) = project(RECORDED);
    let ir = compile_to_ir_with_config_at_path(RECORDED, &source, None).expect("program compiles");
    let runtime = mock_runtime().trace_to(&dir.path().join("traces")).build();
    let recorded = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the recording runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    assert!(matches!(&recorded, corvid_driver::Value::String(kind) if &**kind == "bug"), "{recorded:?}");
    assert_records_category(&trace);

    // The same program replays as before.
    let replay = mock_runtime().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("the same program replays");
    assert_eq!(replayed.to_string(), recorded.to_string());

    // So does a trace written before the reply type was recorded.
    let earlier = dir.path().join("earlier.jsonl");
    as_written_before(&trace, &earlier);
    let replay = mock_runtime().replay_from(&earlier).build();
    let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("an earlier trace replays");
    assert_eq!(replayed.to_string(), recorded.to_string());

    // A program whose prompt now returns another type stops, naming both.
    let (changed_dir, changed_source) = project(CHANGED);
    let changed = compile_to_ir_with_config_at_path(CHANGED, &changed_source, None).expect("the changed program compiles");
    let replay = mock_runtime().replay_from(&trace).build();
    let error = run_ir_with_runtime(&changed, None, vec![], &replay).await.expect_err("a changed return type diverges");
    let said = error.to_string();
    assert!(said.contains("diverge"), "{said}");
    assert_names_the_change(&said);
    drop(changed_dir);
}

#[test]
fn a_changed_return_type_diverges_as_a_built_program() {
    corvid_test_paths::linked_test_tools_staticlib();
    let build = |program: &str| {
        let (dir, source) = project(program);
        let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");
        let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
        (dir, binary)
    };
    let (dir, recorded_binary) = build(RECORDED);
    let (_changed_dir, changed_binary) = build(CHANGED);
    let run = |binary: &Path, trace: &Path, replay: Option<&Path>| {
        let mut command = Command::new(binary);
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
    let output = run(&recorded_binary, &trace, None);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "bug");
    assert_records_category(&trace);

    let replayed = run(&recorded_binary, &dir.path().join("replayed.jsonl"), Some(&trace));
    assert!(replayed.status.success(), "the same program replays: {}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), "bug");

    let earlier = dir.path().join("earlier.jsonl");
    as_written_before(&trace, &earlier);
    let replayed = run(&recorded_binary, &dir.path().join("replayed-earlier.jsonl"), Some(&earlier));
    assert!(replayed.status.success(), "an earlier trace replays: {}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), "bug");

    let diverged = run(&changed_binary, &dir.path().join("diverged.jsonl"), Some(&trace));
    let stderr = String::from_utf8_lossy(&diverged.stderr);
    assert!(!diverged.status.success(), "a changed return type diverges");
    assert!(stderr.contains("diverge"), "{stderr}");
    assert_names_the_change(&stderr);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_record_is_named_on_the_interpreter() {
    let compile = |program: &str| {
        let (dir, source) = project(program);
        let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
        (dir, ir)
    };
    let (dir, recorded_ir) = compile(RECORDED_RECORD);
    let runtime = mock_runtime().trace_to(&dir.path().join("traces")).build();
    let recorded = run_ir_with_runtime(&recorded_ir, None, vec![], &runtime).await.expect("the recording runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    assert!(matches!(&recorded, corvid_driver::Value::String(number) if &**number == "7"), "{recorded:?}");
    assert_eq!(recorded_type_names(&trace), vec![Some("Invoice".to_string())]);

    // Another record is named by both names.
    let (_changed_dir, changed_ir) = compile(CHANGED_RECORD);
    let replay = mock_runtime().replay_from(&trace).build();
    let error = run_ir_with_runtime(&changed_ir, None, vec![], &replay).await.expect_err("a changed record diverges");
    assert_names_the_record_change(&error.to_string());

    // A trace written before names were recorded replays the same
    // program: the name is part of no match.
    let earlier = dir.path().join("earlier.jsonl");
    as_written_before_names(&trace, &earlier);
    let replay = mock_runtime().replay_from(&earlier).build();
    let replayed = run_ir_with_runtime(&recorded_ir, None, vec![], &replay).await.expect("an earlier trace replays");
    assert_eq!(replayed.to_string(), recorded.to_string());
    // And a changed record against it is told by shape.
    let replay = mock_runtime().replay_from(&earlier).build();
    let said = run_ir_with_runtime(&changed_ir, None, vec![], &replay).await.expect_err("it still diverges").to_string();
    assert!(said.contains("returns the shape {") && said.contains("returning the shape {"), "{said}");

    // The same fields under a new name are asked the same thing.
    let (_renamed_dir, renamed_ir) = compile(RENAMED_RECORD);
    let replay = mock_runtime().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&renamed_ir, None, vec![], &replay).await.expect("a renamed record replays");
    assert_eq!(replayed.to_string(), recorded.to_string());
}

#[test]
fn a_changed_record_is_named_as_a_built_program() {
    corvid_test_paths::linked_test_tools_staticlib();
    let build = |program: &str| {
        let (dir, source) = project(program);
        let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");
        let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
        (dir, binary)
    };
    let (dir, recorded_binary) = build(RECORDED_RECORD);
    let (_changed_dir, changed_binary) = build(CHANGED_RECORD);
    let (_renamed_dir, renamed_binary) = build(RENAMED_RECORD);
    let run = |binary: &Path, trace: &Path, replay: Option<&Path>| {
        let mut command = Command::new(binary);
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
    let output = run(&recorded_binary, &trace, None);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "7");
    assert_eq!(recorded_type_names(&trace), vec![Some("Invoice".to_string())]);

    let diverged = run(&changed_binary, &dir.path().join("diverged.jsonl"), Some(&trace));
    assert!(!diverged.status.success(), "a changed record diverges");
    assert_names_the_record_change(&String::from_utf8_lossy(&diverged.stderr));

    let earlier = dir.path().join("earlier.jsonl");
    as_written_before_names(&trace, &earlier);
    let replayed = run(&recorded_binary, &dir.path().join("replayed-earlier.jsonl"), Some(&earlier));
    assert!(replayed.status.success(), "an earlier trace replays: {}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), "7");
    let diverged = run(&changed_binary, &dir.path().join("diverged-earlier.jsonl"), Some(&earlier));
    let said = String::from_utf8_lossy(&diverged.stderr);
    assert!(!diverged.status.success(), "it still diverges");
    assert!(said.contains("returns the shape {") && said.contains("returning the shape {"), "{said}");

    let replayed = run(&renamed_binary, &dir.path().join("renamed.jsonl"), Some(&trace));
    assert!(replayed.status.success(), "a renamed record replays: {}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), "7");
}
