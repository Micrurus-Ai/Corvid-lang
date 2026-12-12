//! An answer that quotes nothing from what it must cite is a model that
//! could not answer (`docs/proposals/a-failed-citation-check-can-be-caught.md`;
//! `docs/launch/breadth-test.md`, finding 22).
//!
//! A prompt that `cites ... strictly` refuses an answer that does not
//! quote its grounded input. That refusal used to stop the run whatever
//! the program wrote around the call, so a page that asks questions of
//! notes answered HTTP 500 on an ordinary day. It is now an outage of
//! kind `Model`: `try ... else` answers it, and without a `try` the run
//! still stops with the same words. An answer that does cite is returned
//! as before.

use std::path::Path;
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"];

const NOTES: &str = r#"database notebook:
    engine: sqlite
    location: "notes.sqlite"

table Note grounded in notebook:
    key id: Int numbered
    text: String

prompt answer(question: String, found: List<Grounded<Note>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} using only these notes: {found}"

agent found_notes() -> List<Grounded<Note>>:
    if Note.all().count() == 0:
        kept = Note.add("The dentist appointment is on Tuesday at 3pm.")
    return Note.where(n -> n.text.contains("dentist")).take(5)
"#;

const ASKED: &str = r#"Answer \"When is my appointment?\" using only these notes: [{\"id\":1,\"revision\":1,\"text\":\"The dentist appointment is on Tuesday at 3pm.\"}]"#;

/// A project whose recorded answer to the one question is `answer`.
fn project(main: &str, answer: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"notes\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join("answers")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), format!("{NOTES}\n{main}")).unwrap();
    std::fs::write(dir.path().join("answers").join("answer.jsonl"), format!("{{\"asked\": \"{ASKED}\", \"answer\": \"{answer}\"}}\n")).unwrap();
    for step in [&["migrate", "plan"][..], &["migrate", "up"][..]] {
        let ran = corvid(dir.path(), step);
        assert!(ran.status.success(), "corvid {}: {}", step.join(" "), said(&ran));
    }
    dir
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(dir);
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn run(dir: &Path) -> Output {
    corvid(dir, &["run", "--target", "interp"])
}

const WITH_A_FALLBACK: &str = "agent asked(found: List<Grounded<Note>>) -> Result<Grounded<String>, String>:\n    return try Ok(answer(\"When is my appointment?\", found)) else Err(\"the notes do not answer that\")\n\nagent main() -> String:\n    return match asked(found_notes()):\n        Ok(reply) -> \"answer: \" + reply\n        Err(why) -> why\n";
const WITHOUT_ONE: &str = "agent main() -> String:\n    found = found_notes()\n    return \"answer: \" + answer(\"When is my appointment?\", found)\n";
const QUOTES_NOTHING: &str = "I am sorry, I cannot help with that request.";
const QUOTES_THE_NOTE: &str = "The dentist appointment is on Tuesday at 3pm.";

#[test]
fn a_fallback_answers_when_the_model_quotes_nothing() {
    let dir = project(WITH_A_FALLBACK, QUOTES_NOTHING);
    let ran = run(dir.path());
    let out = said(&ran);
    assert!(ran.status.success(), "{out}");
    assert!(out.contains("the notes do not answer that"), "{out}");
    assert!(!out.contains("I am sorry"), "the uncited answer must not reach the program: {out}");
}

#[test]
fn without_a_try_the_run_still_stops_and_says_why() {
    let dir = project(WITHOUT_ONE, QUOTES_NOTHING);
    let ran = run(dir.path());
    let out = said(&ran);
    assert!(!ran.status.success(), "{out}");
    assert!(out.contains("citation verification failed for prompt `answer`"), "{out}");
}

#[test]
fn an_answer_that_quotes_the_note_is_returned_and_the_fallback_does_not_run() {
    let dir = project(WITH_A_FALLBACK, QUOTES_THE_NOTE);
    let ran = run(dir.path());
    let out = said(&ran);
    assert!(ran.status.success(), "{out}");
    assert!(out.contains("answer: The dentist appointment is on Tuesday at 3pm."), "{out}");
    assert!(!out.contains("the notes do not answer that"), "{out}");
}
