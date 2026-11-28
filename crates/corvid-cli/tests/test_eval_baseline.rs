//! B49 E2 and E3: `corvid test` runs a file's `eval` declarations from the
//! recorded answers, gives each a score, and fails when a score falls below
//! the committed baseline in `.corvid-evals/<file>.json`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"];

fn corvid(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    cmd.args(args).current_dir(dir);
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"].iter()) {
        cmd.env_remove(key);
    }
    cmd.output().expect("run corvid")
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

const EVALS: &str = "eval starter_summary:\n    \
    summary = summarize(\"Report due Friday. Call the bank. Buy milk.\")\n    \
    assert summary.urgent\n    \
    assert similar summary.text, \"The report is due Friday and you need to call the bank.\" min 0.3\n";

/// A `corvid new` project with `extra` added to its source.
fn project(parent: &Path, extra: &str) -> PathBuf {
    let created = corvid(parent, &["new", "notes"]);
    assert!(created.status.success(), "{}", text(&created));
    let project = parent.join("notes");
    let main = project.join("src").join("main.cor");
    let source = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("{source}\n{extra}")).unwrap();
    project
}

/// Make the recorded answer worse: not urgent, and a different summary.
fn worsen_the_recorded_answer(project: &Path) {
    let answers = project.join("answers").join("summarize.jsonl");
    let recorded = std::fs::read_to_string(&answers).unwrap();
    let worse = recorded
        .replace("\"urgent\": true", "\"urgent\": false")
        .replace("The report is due Friday, and you also need to call the bank and buy milk.", "Milk.");
    assert_ne!(recorded, worse, "the starter's recorded answer changed shape");
    std::fs::write(&answers, worse).unwrap();
}

fn set_source(project: &Path, extra: &str) {
    let main = project.join("src").join("main.cor");
    let source = std::fs::read_to_string(&main).unwrap();
    let base = source.split("\neval ").next().unwrap().to_string();
    std::fs::write(&main, format!("{base}\n{extra}")).unwrap();
}

#[test]
fn evals_run_from_recorded_answers_and_are_reported_before_a_baseline_exists() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), EVALS);
    let run = corvid(&project, &["test", "src/main.cor"]);
    let out = text(&run);
    assert!(run.status.success(), "{out}");
    assert!(out.contains("starter_summary"), "{out}");
    assert!(out.contains("No eval baseline yet") && out.contains("corvid test --update-baseline"), "{out}");
}

#[test]
fn a_score_below_the_baseline_fails_the_run_and_names_the_assertion() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), EVALS);
    let record = corvid(&project, &["test", "src/main.cor", "--update-baseline"]);
    assert!(record.status.success(), "{}", text(&record));
    let baseline = project.join("src").join(".corvid-evals").join("main.json");
    let written = std::fs::read_to_string(&baseline).expect("the baseline is written beside the source");
    assert!(written.contains("corvid.eval_baseline.v1") && written.contains("starter_summary"), "{written}");

    let same = corvid(&project, &["test", "src/main.cor"]);
    assert!(same.status.success(), "the same answers give the same scores: {}", text(&same));
    assert!(text(&same).contains("No eval regressed"), "{}", text(&same));

    worsen_the_recorded_answer(&project);
    let worse = corvid(&project, &["test", "src/main.cor"]);
    let out = text(&worse);
    assert!(!worse.status.success(), "a lower score must fail the run: {out}");
    assert!(out.contains("REGRESSED"), "{out}");
    assert!(out.contains("assert summary.urgent") || out.contains("summary.urgent"), "the regressed assertion is named: {out}");
    assert!(out.contains("corvid test --update-baseline"), "{out}");
}

#[test]
fn a_removed_eval_and_a_new_failing_eval_regress_but_a_new_passing_one_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), EVALS);
    assert!(corvid(&project, &["test", "src/main.cor", "--update-baseline"]).status.success());

    let passing = "eval always_true:\n    assert true\n";
    set_source(&project, &format!("{EVALS}\n{passing}"));
    let added = corvid(&project, &["test", "src/main.cor"]);
    assert!(added.status.success(), "a new passing eval is fine: {}", text(&added));

    let failing = "eval always_false:\n    assert false\n";
    set_source(&project, &format!("{EVALS}\n{failing}"));
    let new_failing = corvid(&project, &["test", "src/main.cor"]);
    assert!(!new_failing.status.success(), "a new failing eval regresses: {}", text(&new_failing));

    set_source(&project, passing);
    let removed = corvid(&project, &["test", "src/main.cor"]);
    assert!(!removed.status.success(), "a removed eval regresses: {}", text(&removed));
    assert!(text(&removed).contains("removed, but in the baseline"), "{}", text(&removed));
}

#[test]
fn an_unreadable_baseline_fails_the_run_instead_of_switching_the_gate_off() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), EVALS);
    let baseline = project.join("src").join(".corvid-evals").join("main.json");
    std::fs::create_dir_all(baseline.parent().unwrap()).unwrap();
    std::fs::write(&baseline, "not json").unwrap();
    let run = corvid(&project, &["test", "src/main.cor"]);
    assert!(!run.status.success(), "{}", text(&run));
    assert!(text(&run).contains("is not valid"), "{}", text(&run));
}
