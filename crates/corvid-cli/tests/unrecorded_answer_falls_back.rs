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

/// A stand-in for Ollama on this computer: it answers every `POST
/// /api/chat` with `reply` as the model's text, and counts the calls.
fn local_model(reply: &'static str) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            // Read the headers, then as much body as they announce.
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let Ok(read) = stream.read(&mut buffer) else { break };
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|n| n.trim().parse::<usize>().unwrap_or(0)))
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let body = serde_json::json!({ "model": "stand-in", "message": { "role": "assistant", "content": reply }, "done": true }).to_string();
            let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        }
    });
    (address, asked)
}

const UNRECORDED: &str = "name = \"desk\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\nunrecorded = \"ollama:llama3.2\"\n";

/// `[models] unrecorded` names a model on this computer for a question
/// nobody recorded. A recorded answer still comes from the file, and only
/// the new question reaches the model. Every AI tester who built an
/// application with no key found the step answered recorded questions
/// only (2026-12-16).
#[test]
fn a_local_model_named_in_the_project_answers_what_nobody_recorded() {
    // The same program on the interpreter and as a built binary: the
    // feature is one thing, wherever the program runs.
    for target in ["interp", "native"] {
        let dir = project("agent main() -> String:\n    return name(triage(\"The site is down\")) + \"; \" + name(triage(\"My printer is on fire\"))\n");
        std::fs::write(dir.path().join("corvid.toml"), UNRECORDED).unwrap();
        let (address, asked) = local_model(r#"{"variant": "Low"}"#);

        let ran = corvid(dir.path()).args(["run", "--target", target]).env("OLLAMA_BASE_URL", &address).output().unwrap();
        let (out, err) = (String::from_utf8_lossy(&ran.stdout).to_string(), String::from_utf8_lossy(&ran.stderr).to_string());
        assert!(ran.status.success(), "on {target}: {out}\n{err}");
        assert!(out.contains("Urgent; Low"), "on {target}, the recorded answer, then the local model's: {out}\n{err}");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "on {target}, only the question nobody recorded reached the model");
    }
}

/// The line names a model on this computer and nothing else: a hosted
/// model there would spend money on every new question, and is refused
/// before anything runs, with what to write.
#[test]
fn a_hosted_model_named_for_unrecorded_questions_is_refused_before_anything_runs() {
    let dir = project("agent main() -> String:\n    return name(triage(\"The site is down\"))\n");
    std::fs::write(dir.path().join("corvid.toml"), UNRECORDED.replace("ollama:llama3.2", "claude-haiku-5-5")).unwrap();
    for target in ["interp", "native"] {
        let ran = corvid(dir.path()).args(["run", "--target", target]).output().unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        assert!(!ran.status.success(), "on {target}: {said}");
        assert!(said.contains("unrecorded = \"ollama:<name>\"") && said.contains("spend money"), "on {target}: {said}");
    }
}

const LABEL: &str = r#"agent label(message: String) -> String:
    return try name(triage(message)) else "not triaged yet"

agent priority_of(message: String) -> Option<Priority>:
    return try Some(triage(message)) else None

calc shown(priority: Option<Priority>) -> String:
    return match priority:
        Some(_) -> "Triaged"
        None -> "Not sorted yet"
"#;

/// What `corvid test` said on standard error for `tests`, which pass or not.
fn test_said(tests: &str, passes: bool) -> String {
    let dir = project(&format!("{LABEL}\n{tests}"));
    let ran = corvid(dir.path()).args(["test", "src/main.cor"]).output().unwrap();
    assert_eq!(ran.status.success(), passes, "{ran:?}");
    String::from_utf8_lossy(&ran.stderr).to_string()
}

/// The first line of each notice in `said`. A notice goes on to the
/// question and the line to paste, which [`asked`] reads.
fn notices(said: &str) -> Vec<&str> {
    said.lines().filter(|line| line.contains("fallback")).collect()
}

/// Whether `said` holds the whole notice for `question`: the question as
/// it was asked, and the line to paste with that question in it.
fn asked(said: &str, question: &str) -> bool {
    let line = format!("{{\"asked\":{},", serde_json::Value::from(format!("Label this ticket Low, Normal or Urgent: \"{question}\"")));
    said.contains(&format!("    Label this ticket Low, Normal or Urgent: \"{question}\"\n")) && said.contains("add this line to") && said.contains("triage.jsonl") && said.contains(&line)
}

/// The words `corvid run` and `corvid serve` begin the notice with.
const NOTICE: &str = "corvid: answered by a `try ... else` fallback: prompt `triage` has no recorded answer for what it asked. It asked:";

#[test]
fn checking_the_fallback_answer_is_quiet() {
    let said = test_said(r#"test an_unknown_ticket_waits:
    answer = label("Printer")
    assert label("Screen") == "not triaged yet"
    assert "not triaged yet" == answer
"#, true);
    assert!(notices(&said).is_empty() && !said.contains("add this line to"), "{said}");
}

/// The first application's own test (`docs/book/21-your-first-app.md`):
/// the fallback answers `None`, and a calc turns that into words. A calc
/// only computes, so holding its result holds the fallback's answer.
#[test]
fn checking_what_a_calc_makes_of_the_fallback_answer_is_quiet() {
    let said = test_said(r#"test a_recorded_ticket_is_sorted_and_an_unknown_one_is_left_unsorted:
    assert shown(priority_of("The site is down")) == "Triaged"
    assert shown(priority_of("something nobody recorded")) == "Not sorted yet"
"#, true);
    assert!(notices(&said).is_empty() && !said.contains("add this line to"), "{said}");
    // The answer wrapped in `Some`, and a `match` on it, are the answer
    // still; so is a calc given a local that holds it.
    let said = test_said(r#"agent wrapped(message: String) -> Option<String>:
    answer = label(message)
    return Some(answer)

agent sorted(message: String) -> String:
    return match priority_of(message):
        Some(_) -> "Triaged"
        None -> "Not sorted yet"

test the_answer_is_followed_through_what_only_computes:
    kept = priority_of("Keyboard")
    assert wrapped("Printer") == Some("not triaged yet")
    assert sorted("Screen") == "Not sorted yet"
    assert shown(kept) == "Not sorted yet"
"#, true);
    assert!(notices(&said).is_empty() && !said.contains("add this line to"), "{said}");
}

#[test]
fn a_calc_does_not_hide_an_answer_it_was_not_given() {
    // The calc's result is right, and has nothing to do with the fallback.
    let said = test_said(r#"test the_calc_was_given_something_else:
    unchecked = priority_of("Printer")
    assert shown(None) == "Not sorted yet"
"#, true);
    assert_eq!(notices(&said), [NOTICE]);
    assert!(asked(&said, "Printer"), "{said}");
    // An agent may do anything with the answer, so its result is not it.
    let said = test_said(r#"agent describe(priority: Option<Priority>) -> String:
    return shown(priority)

test an_agent_is_not_a_calc:
    assert describe(priority_of("Printer")) == "Not sorted yet"
"#, true);
    assert_eq!(notices(&said), [NOTICE]);
}

#[test]
fn only_the_call_whose_answer_was_checked_is_quiet() {
    let said = test_said(r#"test two_identical_answers:
    first = label("Printer")
    second = label("Screen")
    assert first == "not triaged yet"
    assert second != ""
"#, true);
    assert_eq!(notices(&said), [NOTICE]);
    assert!(asked(&said, "Screen") && !said.contains("Printer"), "{said}");
}

/// A failing test is told what `corvid run` tells: the question as it was
/// asked and the line to paste, so nothing about how a value is written
/// into the question has to be guessed.
#[test]
fn a_failing_test_shows_the_question_and_the_line_to_paste() {
    let said = test_said(r#"test a_surprise:
    assert label("Printer") == "Urgent"
"#, false);
    assert_eq!(notices(&said), [NOTICE]);
    assert!(asked(&said, "Printer"), "{said}");
    // What a calc made of the answer, held to the wrong value.
    let said = test_said(r#"test a_surprise_through_a_calc:
    assert shown(priority_of("Printer")) == "Triaged"
"#, false);
    assert_eq!(notices(&said), [NOTICE]);
    assert!(asked(&said, "Printer"), "{said}");
    // A number and an amount, written into the question as they are asked.
    let said = test_said(r#"prompt band(amount: Decimal, units: Int) -> String:
    """
    Name the price band of {amount} for {units} units.
    """

agent band_of(amount: Decimal, units: Int) -> String:
    return try band(amount, units) else "no band"

test a_band_nobody_recorded:
    amount: Decimal = 19.99
    assert band_of(amount, 3) == "Standard"
"#, false);
    assert_eq!(notices(&said), ["corvid: answered by a `try ... else` fallback: prompt `band` has no recorded answer for what it asked. It asked:"]);
    assert!(said.contains("    Name the price band of \"19.99\" for 3 units.\n"), "{said}");
    assert!(said.contains(r#"{"asked":"Name the price band of \"19.99\" for 3 units.","answer":""}"#) && said.contains("band.jsonl"), "{said}");
}

#[test]
fn two_missing_answers_compared_with_each_other_are_both_said() {
    let said = test_said(r#"test two_surprises:
    assert label("Printer") == label("Screen")
"#, true);
    assert_eq!(notices(&said), [NOTICE, NOTICE]);
    assert!(asked(&said, "Printer") && asked(&said, "Screen"), "{said}");
}

#[test]
fn checking_a_different_value_does_not_hide_a_missing_recording() {
    let said = test_said(r#"test the_length_is_not_the_answer:
    answer = label("Printer")
    assert answer.length() == 15
"#, true);
    assert_eq!(notices(&said), [NOTICE]);
    // A value changed after the call is not the answer either.
    let said = test_said(r#"test the_answer_was_changed:
    answer = label("Printer")
    answer += "!"
    assert answer == "not triaged yet!"
"#, true);
    assert_eq!(notices(&said), [NOTICE]);
    let said = test_said(r#"eval score_the_model:
    assert label("Printer") == "not triaged yet"
"#, true);
    assert_eq!(notices(&said), [NOTICE]);
    assert!(asked(&said, "Printer"), "{said}");
}
