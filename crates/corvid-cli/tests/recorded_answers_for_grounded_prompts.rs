//! A prompt that reads grounded rows can be answered from a recorded
//! answer (breadth test, finding 20).
//!
//! A grounded value is shown to a model as the value it holds; where it
//! came from stays with the runtime. That held for a grounded argument
//! and not for the grounded values inside one: a `List<Grounded<Note>>`
//! was written with each row's sources, including the millisecond it was
//! read. So the model was sent bookkeeping, and the question was a
//! different question on every run. The line the missing-answer message
//! told the author to paste could never match.

use std::path::Path;
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"];

const PROGRAM: &str = r#"database notebook:
    engine: sqlite
    location: "notes.sqlite"

table Note grounded in notebook:
    key id: Int numbered
    text: String

prompt answer(question: String, found: List<Grounded<Note>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} using only these notes: {found}"

agent main() -> String:
    if Note.all().count() == 0:
        kept = Note.add("The dentist appointment is on Tuesday at 3pm.")
    found = Note.where(n -> n.text.contains("dentist")).take(5)
    reply = answer("When is my appointment?", found)
    return "answer: " + reply
"#;

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"notes\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join("answers")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), PROGRAM).unwrap();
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

/// The line the message says to paste, with an answer written in.
fn line_to_paste(message: &str, answer: &str) -> String {
    let line = message.lines().map(str::trim).find(|line| line.starts_with("{\"asked\":")).unwrap_or_else(|| panic!("no line to paste in:\n{message}"));
    line.strip_suffix("\"answer\":\"\"}").unwrap_or_else(|| panic!("the template's answer is not empty text: {line}")).to_string() + &format!("\"answer\":{}}}", serde_json::Value::from(answer))
}

#[test]
fn the_model_is_shown_the_rows_and_not_where_they_came_from() {
    let dir = project();
    let first = run(dir.path());
    let message = said(&first);
    assert!(!first.status.success() && message.contains("has no recorded answer"), "{message}");
    // The question holds the note, and nothing of its provenance.
    assert!(message.contains(r#"[{"id":1,"revision":1,"text":"The dentist appointment is on Tuesday at 3pm."}]"#), "{message}");
    for bookkeeping in ["sources", "timestamp_ms", "retrieval", "Note[1]"] {
        assert!(!message.contains(bookkeeping), "the question carries `{bookkeeping}`:\n{message}");
    }
}

#[test]
fn the_line_the_message_says_to_paste_answers_the_next_run_and_the_one_after() {
    let dir = project();
    let message = said(&run(dir.path()));
    let line = line_to_paste(&message, "The dentist appointment is on Tuesday at 3pm.");
    std::fs::write(dir.path().join("answers").join("answer.jsonl"), format!("{line}\n")).unwrap();

    // The rows are read again, at another moment, on each run. The
    // question is the same question both times.
    for attempt in ["the next run", "the run after"] {
        let ran = run(dir.path());
        let out = said(&ran);
        assert!(ran.status.success(), "{attempt}: {out}");
        assert!(out.contains("answer: The dentist appointment is on Tuesday at 3pm."), "{attempt}: {out}");
    }
}
