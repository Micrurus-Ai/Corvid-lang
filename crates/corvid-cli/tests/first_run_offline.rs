//! B21: a new project's AI step runs with no API key.
//!
//! These tests run `corvid` as a person would on a clean machine: `corvid
//! new`, then `corvid run`, with every provider key removed from the
//! environment. The starter answers from its recorded answers; a changed
//! question is refused with the way to record it; `--live --record`
//! keeps a new answer so the next run needs no key.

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
    cmd.output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn new_project(parent: &Path) -> PathBuf {
    let created = corvid(parent, &["new", "notes"], &[]);
    assert!(created.status.success(), "{}", text(&created));
    parent.join("notes")
}

#[test]
fn a_new_projects_ai_step_runs_with_no_api_key() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let run = corvid(&project, &["run", "--target", "interp"], &[]);
    let out = text(&run);
    assert!(run.status.success(), "{out}");
    assert!(out.contains("Hello, Corvid!"), "{out}");
    assert!(out.contains("Summary: The report is due Friday"), "the recorded answer, decoded as a Summary: {out}");
}

#[test]
fn a_question_with_no_recorded_answer_is_refused_with_the_way_to_record_it() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let main = project.join("src/main.cor");
    let source = std::fs::read_to_string(&main).unwrap().replace("Buy milk.", "Buy bread.");
    std::fs::write(&main, source).unwrap();
    let run = corvid(&project, &["run", "--target", "interp"], &[]);
    let out = text(&run);
    assert!(!run.status.success(), "a changed question is never guessed: {out}");
    assert!(out.contains("`summarize`") && out.contains("--live --record"), "{out}");
}

#[test]
fn live_and_record_keep_a_new_answer_so_the_next_run_needs_no_key() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let main = project.join("src/main.cor");
    let source = std::fs::read_to_string(&main).unwrap().replace("Buy milk.", "Buy bread.");
    std::fs::write(&main, source).unwrap();
    // The test's stand-in for a live model.
    let live = [
        ("CORVID_MODEL", "stand-in-model"),
        ("CORVID_TEST_MOCK_LLM", "1"),
        ("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"summarize": {"text": "Bread is on the list.", "urgent": false}}"#),
    ];
    let recorded = corvid(&project, &["run", "--target", "interp", "--live", "--record"], &live);
    let out = text(&recorded);
    assert!(recorded.status.success(), "{out}");
    assert!(out.contains("Summary: Bread is on the list."), "{out}");
    let answers = std::fs::read_to_string(project.join("answers/summarize.jsonl")).unwrap();
    assert!(answers.contains("Buy bread.") && answers.contains("Bread is on the list."), "{answers}");

    let offline = corvid(&project, &["run", "--target", "interp"], &[]);
    let out = text(&offline);
    assert!(offline.status.success(), "{out}");
    assert!(out.contains("Summary: Bread is on the list."), "answered from the new recording, with no key: {out}");
}

/// First run offline F3b: the starter's AI step runs as native code too,
/// answering from the same recorded answers, with no key, and a changed
/// question is refused there as it is on the interpreter.
#[test]
fn a_new_projects_ai_step_runs_natively_from_its_recorded_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let run = corvid(&project, &["run", "--target", "native"], &[]);
    let out = text(&run);
    assert!(run.status.success(), "{out}");
    assert!(out.contains("Summary: The report is due Friday"), "the recorded answer, decoded natively: {out}");

    let main = project.join("src/main.cor");
    let source = std::fs::read_to_string(&main).unwrap().replace("Buy milk.", "Buy bread.");
    std::fs::write(&main, source).unwrap();
    let changed = corvid(&project, &["run", "--target", "native"], &[]);
    let out = text(&changed);
    assert!(!changed.status.success(), "a changed question is never guessed natively either: {out}");
    assert!(out.contains("`summarize`") && out.contains("--live --record"), "{out}");
    // The line names the prompt once (first-hour audit, 2026-12-07).
    assert!(!out.contains("prompt `summarize`: prompt `summarize`"), "{out}");
}

/// First-hour audit, 2026-12-07: the quickstart said to set a provider's
/// key and run `--live --record`, which stopped with "no LLM model
/// configured" and no word about keys. A key alone does not choose a model,
/// so the refusal says both things a newcomer has to set.
#[test]
fn asking_a_live_model_with_none_named_says_what_to_set() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let main = project.join("src/main.cor");
    let source = std::fs::read_to_string(&main).unwrap().replace("Buy milk.", "Buy bread.");
    std::fs::write(&main, source).unwrap();
    for target in ["interp", "native"] {
        let live = corvid(&project, &["run", "--target", target, "--live", "--record"], &[]);
        let out = text(&live);
        assert!(!live.status.success(), "{target}: {out}");
        assert!(out.contains("CORVID_MODEL") && out.contains("ANTHROPIC_API_KEY"), "{target}: {out}");
        assert!(out.contains("A key alone does not choose a model"), "{target}: {out}");
    }
}

/// Outsider dry run, 2026-12-10: a program in one file has no
/// `corvid.toml`, so nothing says its prompts are answered from recorded
/// answers. `corvid test` answers from them anyway, so a newcomer who
/// pasted the line the test gave them then ran the program and was told
/// only to name a model. The refusal names the recorded answers too, and
/// following it runs the program with no key.
#[test]
fn a_program_with_no_model_is_told_how_to_use_its_recorded_answers() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("main.cor"),
        "prompt label(message: String) -> String:
    \"Label this message. Message: {message}\"

agent main() -> String:
    return label(\"down\")
",
    )
    .unwrap();
    std::fs::create_dir(tmp.path().join("answers")).unwrap();
    std::fs::write(tmp.path().join("answers/label.jsonl"), "{\"asked\":\"Label this message. Message: \\\"down\\\"\",\"answer\":\"Urgent\"}
").unwrap();

    let refused = corvid(tmp.path(), &["run", "main.cor", "--target", "interp"], &[]);
    let out = text(&refused);
    assert!(!refused.status.success(), "{out}");
    assert!(out.contains("CORVID_ANSWERS=recorded") && out.contains("answers = \"recorded\""), "{out}");

    let answered = corvid(tmp.path(), &["run", "main.cor", "--target", "interp"], &[("CORVID_ANSWERS", "recorded")]);
    let out = text(&answered);
    assert!(answered.status.success() && out.contains("Urgent"), "{out}");
}

/// First-hour audit: `corvid test` in a new project tests its entry file,
/// as `corvid run` and `corvid check` do, with no key; outside a project it
/// says what to pass.
#[test]
fn corvid_test_in_a_new_project_tests_its_entry_file() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let tested = corvid(&project, &["test"], &[]);
    let out = text(&tested);
    assert!(!out.contains("Legacy verification targets"), "a project is tested, not refused: {out}");
    assert!(tested.status.success(), "{out}");
    assert!(out.contains("1 passed, 0 failed"), "the starter's own test passes from its recorded answers: {out}");

    let outside = corvid(tmp.path(), &["test"], &[]);
    assert!(!outside.status.success());
    assert!(text(&outside).contains("in a Corvid project to test its `src/main.cor`"), "{}", text(&outside));
}

/// First-hour audit, macOS stumble 33: `corvid build` of the starter makes
/// a binary that asks a live model, though `corvid run` answered from the
/// recordings, so the binary stopped at once with no model named. The build
/// now says so and how to run the binary from the recordings, and that way
/// works.
#[test]
fn building_a_project_with_recorded_answers_says_how_to_run_the_binary() {
    let tmp = tempfile::tempdir().unwrap();
    let project = new_project(tmp.path());
    let build = corvid(&project, &["build"], &[]);
    let out = text(&build);
    assert!(build.status.success(), "{out}");
    assert!(out.contains("the built binary asks a live model") && out.contains("CORVID_RECORDED_ANSWERS_DIR="), "{out}");

    let binary = project.join("target/bin/main");
    let answers = project.join("answers");
    let mut cmd = Command::new(&binary);
    cmd.current_dir(&project).env("CORVID_RECORDED_ANSWERS_DIR", &answers);
    for key in PROVIDER_KEYS.iter().chain(["CORVID_MODEL", "CORVID_TEST_MOCK_LLM"].iter()) {
        cmd.env_remove(key);
    }
    let run = cmd.output().unwrap();
    let out = text(&run);
    assert!(run.status.success(), "{out}");
    assert!(out.contains("Summary: The report is due Friday"), "the binary answers from the recordings: {out}");
}
