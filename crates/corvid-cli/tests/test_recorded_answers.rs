//! B49 E1: `corvid test` answers a prompt from the project's recorded
//! answers (B21), so a check needs no key, costs nothing and answers alike
//! on every machine; `--live` asks a model by name.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"];

fn corvid(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    cmd.args(args).current_dir(dir);
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"].iter()) {
        cmd.env_remove(key);
    }
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.output().expect("run corvid")
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// A `corvid new` project whose source also holds `test` declarations.
fn project_with_tests(parent: &Path, tests: &str) -> PathBuf {
    let created = corvid(parent, &["new", "notes"], &[]);
    assert!(created.status.success(), "{}", text(&created));
    let project = parent.join("notes");
    let main = project.join("src").join("main.cor");
    let source = std::fs::read_to_string(&main).unwrap();
    // These tests bring their own; the starter's own test (which ends the
    // file) is left out, so a stand-in model answers only theirs.
    let source = source.split("\ntest notes_with_a_deadline_are_urgent:").next().unwrap();
    std::fs::write(&main, format!("{source}\n{tests}")).unwrap();
    project
}

const RECORDED: &str = "test the_starter_notes_are_urgent:\n    \
    summary = summarize(\"Report due Friday. Call the bank. Buy milk.\")\n    \
    assert summary.urgent\n";

#[test]
fn a_check_answers_its_prompt_from_the_recorded_answers_with_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let project = project_with_tests(dir.path(), RECORDED);
    let run = corvid(&project, &["test", "src/main.cor"], &[]);
    assert!(run.status.success(), "{}", text(&run));
}

#[test]
fn a_question_with_no_recorded_answer_names_the_way_to_record_one() {
    let dir = tempfile::tempdir().unwrap();
    let tests = "test new_notes:\n    summary = summarize(\"Water the plants.\")\n    assert summary.urgent == false\n";
    let project = project_with_tests(dir.path(), tests);
    let run = corvid(&project, &["test", "src/main.cor"], &[]);
    assert!(!run.status.success(), "a missing answer must not pass: {}", text(&run));
    assert!(text(&run).contains("corvid run --live --record"), "{}", text(&run));
}

#[test]
fn live_asks_a_model_instead() {
    let dir = tempfile::tempdir().unwrap();
    let tests = "test new_notes:\n    summary = summarize(\"Water the plants.\")\n    assert summary.urgent == false\n";
    let project = project_with_tests(dir.path(), tests);
    // The test's stand-in for a live model.
    let live = [
        ("CORVID_MODEL", "stand-in-model"),
        ("CORVID_TEST_MOCK_LLM", "1"),
        ("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"summarize": {"text": "Water the plants.", "urgent": false}}"#),
    ];
    let run = corvid(&project, &["test", "src/main.cor", "--live"], &live);
    assert!(run.status.success(), "{}", text(&run));
}
