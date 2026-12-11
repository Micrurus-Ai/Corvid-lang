//! A question nobody recorded an answer for is a model that could not
//! answer (`docs/proposals/unrecorded-answer-is-a-model-failure.md`).
//!
//! A project that answers from recorded answers used to fail on any
//! question outside them, and under `corvid serve` that was an HTTP 500
//! with the request's work lost. `try ... else`, the language's answer to
//! a model that cannot answer, did not catch it. It does now: the
//! fallback runs, the failure reads as `Model`, and Corvid says on
//! standard error that a fallback answered, with the line to paste.
//! Without a `try`, the run still stops with that message.

mod serve_support;

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"];

const PROMPT: &str = r#"traces: none

type Priority:
    | Low
    | Normal
    | Urgent

prompt triage(message: String) -> Priority:
    """
    Label this ticket Low, Normal or Urgent: {message}
    """

agent name(priority: Priority) -> String:
    return match priority:
        Low -> "Low"
        Normal -> "Normal"
        Urgent -> "Urgent"
"#;

/// One answer is recorded: "The site is down" is Urgent.
const ANSWER: &str = r#"{"asked": "Label this ticket Low, Normal or Urgent: \"The site is down\"", "answer": {"variant": "Urgent"}}"#;

fn project(rest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"desk\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("main.cor"), format!("{PROMPT}\n{rest}")).unwrap();
    std::fs::create_dir_all(dir.path().join("answers")).unwrap();
    std::fs::write(dir.path().join("answers").join("triage.jsonl"), format!("{ANSWER}\n")).unwrap();
    dir
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command
}

fn run(dir: &Path) -> Output {
    corvid(dir).args(["run", "--target", "interp"]).output().unwrap()
}

#[test]
fn a_fallback_answers_a_question_nobody_recorded_and_says_so() {
    let dir = project(
        "agent label(message: String) -> String:\n    return try name(triage(message)) else \"not triaged yet\"\n\nagent main() -> String:\n    return label(\"The site is down\") + \"; \" + label(\"My printer is on fire\")\n",
    );
    let ran = run(dir.path());
    let (out, err) = (String::from_utf8_lossy(&ran.stdout).to_string(), String::from_utf8_lossy(&ran.stderr).to_string());
    assert!(ran.status.success(), "the fallback answered, so the run finishes:\n{out}\n{err}");
    assert!(out.contains("Urgent; not triaged yet"), "the recorded answer, then the fallback: {out}");
    // Nothing is hidden: the author is told a fallback answered, for which
    // question, and the line that would record an answer.
    assert!(err.contains("answered by a `try ... else` fallback"), "{err}");
    assert!(err.contains("My printer is on fire") && err.contains("add this line to"), "{err}");
    assert!(!err.contains("The site is down"), "the question that had an answer is not mentioned: {err}");
}

#[test]
fn the_failure_a_fallback_reads_is_a_model_failure() {
    let dir = project(
        "agent kind(failure: Failure) -> String:\n    return match failure.kind:\n        Model -> \"the model could not answer\"\n        _ -> \"something else\"\n\nagent main() -> String:\n    return try name(triage(\"My printer is on fire\")) else failure -> kind(failure)\n",
    );
    let ran = run(dir.path());
    let out = String::from_utf8_lossy(&ran.stdout).to_string();
    assert!(ran.status.success(), "{out}{}", String::from_utf8_lossy(&ran.stderr));
    assert!(out.contains("the model could not answer"), "{out}");
}

#[test]
fn without_a_try_the_run_still_stops_with_the_line_to_paste() {
    let dir = project("agent main() -> String:\n    return name(triage(\"My printer is on fire\"))\n");
    let ran = run(dir.path());
    let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    assert!(!ran.status.success(), "an unrecorded question is never guessed: {said}");
    assert!(said.contains("has no recorded answer") && said.contains("add this line to"), "{said}");
    assert!(!said.contains("answered by a `try ... else` fallback"), "{said}");
}

#[test]
fn a_served_route_answers_from_its_fallback_instead_of_failing() {
    let dir = project(
        "server desk:\n    route GET \"/known\" -> json String:\n        return try name(triage(\"The site is down\")) else \"not triaged yet\"\n\n    route GET \"/unseen\" -> json String:\n        return try name(triage(\"My printer is on fire\")) else \"not triaged yet\"\n\n    route GET \"/unhandled\" -> json String:\n        return name(triage(\"My printer is on fire\"))\n",
    );
    let mut command = corvid(dir.path());
    command.args(["serve", "src/main.cor", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let get = |path: &str| serve_support::request(port, "GET", path, "", &[]).map(|(status, _, body)| (status, body));
    let known = get("/known");
    let unseen = get("/unseen");
    let unhandled = get("/unhandled");
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(known, Some((200, serde_json::json!("Urgent"))));
    assert_eq!(unseen, Some((200, serde_json::json!("not triaged yet"))), "the route's own fallback, not a failure");
    let (status, _) = unhandled.expect("the request completes");
    assert_eq!(status, 500, "a route that handles nothing still fails loudly");
}
