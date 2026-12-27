//! A recorded answer its prompt's type refuses is a mistake in the
//! project's own answers file, and Corvid says which line to correct.
//!
//! A line `"answer": "Vehicle"` for a prompt that returns one of Low,
//! Normal and Urgent used to vanish inside `try ... else`: the fallback
//! answered and nothing was printed, where a question nobody recorded gets
//! a notice. Without the `try` the run stopped with the type's reason, and
//! no file or line (readiness 687).
//!
//! Now the notice a fallback prints names the prompt, the reason, the line
//! and the file, and so does the stop without a `try`. A model's unusable
//! reply caught by `try ... else` is the program handling a model's
//! mistake as written, and stays silent.
//!
//! This holds on the interpreter. Native code does not say it yet: the
//! test of both engines at the end is ignored until it does.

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

agent label(message: String) -> String:
    return try name(triage(message)) else "not triaged yet"
"#;

/// Five answers. The third, for "My printer is on fire", is `Vehicle`,
/// which is not a priority.
const ANSWERS: &str = r#"{"asked": "Label this ticket Low, Normal or Urgent: \"The site is down\"", "answer": "Urgent"}
{"asked": "Label this ticket Low, Normal or Urgent: \"A typo on the pricing page\"", "answer": "Low"}
{"asked": "Label this ticket Low, Normal or Urgent: \"My printer is on fire\"", "answer": "Vehicle"}
{"asked": "Label this ticket Low, Normal or Urgent: \"The lights are out\"", "answer": "Normal"}
{"asked": "Label this ticket Low, Normal or Urgent: \"Invoices are late\"", "answer": "Normal"}
"#;

/// What is said of the third answer, up to the file's name.
const REFUSED: &str = "prompt `triage` has a recorded answer its type does not accept (";
const REASON: &str = "expected one of Low, Normal, Urgent, found \"Vehicle\"";
const NOTICE: &str = "corvid: answered by a `try ... else` fallback: prompt `triage` has a recorded answer its type does not accept (";

/// A project at `main` whose `corvid.toml` has `models` under `[models]`.
fn project(main: &str, models: &str, rest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), format!("name = \"desk\"\nversion = \"0.1.0\"\n\n[models]\n{models}\n")).unwrap();
    std::fs::create_dir_all(dir.path().join(main).parent().unwrap()).unwrap();
    std::fs::write(dir.path().join(main), format!("{PROMPT}\n{rest}")).unwrap();
    std::fs::create_dir_all(dir.path().join("answers")).unwrap();
    std::fs::write(dir.path().join("answers").join("triage.jsonl"), ANSWERS).unwrap();
    dir
}

fn recorded(rest: &str) -> tempfile::TempDir {
    project("src/main.cor", "answers = \"recorded\"", rest)
}

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir).stdin(Stdio::null());
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command
}

fn run(dir: &Path, target: &str) -> Output {
    corvid(dir).args(["run", "--target", target]).output().unwrap()
}

fn said(ran: &Output) -> (String, String) {
    (String::from_utf8_lossy(&ran.stdout).to_string(), String::from_utf8_lossy(&ran.stderr).to_string())
}

/// The lines of `err` that tell of a fallback.
fn notices(err: &str) -> Vec<&str> {
    err.lines().filter(|line| line.starts_with("corvid: answered by")).collect()
}

/// `line` names the third line of the prompt's answers file, and ends there.
fn names_the_third_line(line: &str) -> bool {
    let Some((_, place)) = line.split_once("); correct line 3 of `") else { return false };
    place.ends_with("triage.jsonl`") && place.replace('\\', "/").contains("answers/triage.jsonl")
}

const MAIN: &str = "agent main() -> String:\n    return label(\"The site is down\") + \"; \" + label(\"My printer is on fire\") + \"; \" + label(\"The lights are out\")\n";

#[test]
fn a_fallback_that_answers_for_a_refused_recorded_answer_names_its_line() {
    let dir = recorded(MAIN);
    let ran = run(dir.path(), "interp");
    let (out, err) = said(&ran);
    assert!(ran.status.success(), "the fallback answered, so the run finishes:\n{out}\n{err}");
    assert_eq!(out.trim(), "Urgent; not triaged yet; Normal", "two recorded answers, and the fallback between them");
    // One notice, for the answer the type refused: the prompt, the type's
    // reason, the line and the file. The answers the type accepted, on the
    // lines around it, are not mentioned.
    let notices = notices(&err);
    assert_eq!(notices.len(), 1, "{err}");
    assert!(notices[0].starts_with(NOTICE) && notices[0].contains(REASON), "{}", notices[0]);
    assert!(names_the_third_line(notices[0]), "{}", notices[0]);
}

#[test]
fn recorded_answers_the_type_accepts_print_nothing() {
    let dir = recorded("agent main() -> String:\n    return label(\"The site is down\") + \"; \" + label(\"Invoices are late\")\n");
    let ran = run(dir.path(), "interp");
    let (out, err) = said(&ran);
    assert!(ran.status.success(), "{out}\n{err}");
    assert_eq!(out.trim(), "Urgent; Normal");
    assert!(notices(&err).is_empty() && !err.contains("recorded answer"), "{err}");
}

#[test]
fn without_a_try_the_stop_names_the_line_to_correct() {
    let dir = recorded("agent main() -> String:\n    return name(triage(\"My printer is on fire\"))\n");
    let ran = run(dir.path(), "interp");
    let (out, err) = said(&ran);
    assert!(!ran.status.success(), "an answer the type refuses is never used: {out}\n{err}");
    let stop = err.lines().find(|line| line.contains("unusable reply")).unwrap_or_else(|| panic!("the stop: {err}"));
    assert!(stop.contains(&format!("unusable reply: {REFUSED}")) && stop.contains(REASON), "{stop}");
    assert!(names_the_third_line(stop), "{stop}");
    assert!(notices(&err).is_empty(), "no fallback answered: {err}");
}

/// A model's reply the type refuses is the model's mistake, and a
/// `try ... else` around the call is the program's answer to it: nothing
/// is printed. The stand-in model tests use answers `Vehicle` here, with
/// the same answers file on disk, which this run does not read.
#[test]
fn a_models_unusable_reply_caught_by_a_fallback_stays_silent() {
    let dir = project("src/main.cor", "", MAIN);
    let ran = corvid(dir.path())
        .args(["run", "--target", "interp"])
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"triage": "Vehicle"}"#)
        .env("CORVID_MODEL", "mock-model")
        .output()
        .unwrap();
    let (out, err) = said(&ran);
    assert!(ran.status.success(), "{out}\n{err}");
    assert!(out.contains("not triaged yet"), "the fallback answered: {out}");
    assert!(notices(&err).is_empty() && !err.contains("recorded answer"), "{err}");
}

/// The failure a fallback reads says the same as the stop does.
#[test]
fn the_failure_a_fallback_reads_names_the_line_too() {
    let dir = recorded("agent main() -> String:\n    return try name(triage(\"My printer is on fire\")) else failure -> failure.message\n");
    let ran = run(dir.path(), "interp");
    let (out, err) = said(&ran);
    assert!(ran.status.success(), "{out}\n{err}");
    let message = out.trim();
    assert!(message.starts_with(&format!("unusable reply: {REFUSED}")) && message.contains(REASON), "{message}");
    assert!(names_the_third_line(message), "{message}");
}

/// `corvid serve` writes the notice to its log, and the route still
/// answers from its fallback.
#[test]
fn a_served_routes_fallback_says_so_in_the_log() {
    let dir = project(
        "main.cor",
        "answers = \"recorded\"",
        "server desk:\n    route GET \"/fire\" -> json String:\n        return label(\"My printer is on fire\")\n\n    route GET \"/down\" -> json String:\n        return label(\"The site is down\")\n",
    );
    let log = dir.path().join("served.log");
    let mut command = corvid(dir.path());
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).stderr(Stdio::from(std::fs::File::create(&log).unwrap()));
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let get = |path: &str| serve_support::request(port, "GET", path, "", &[]).map(|(status, _, body)| (status, body));
    let (fire, down) = (get("/fire"), get("/down"));
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(fire, Some((200, serde_json::json!("not triaged yet"))), "the route's own fallback answers");
    assert_eq!(down, Some((200, serde_json::json!("Urgent"))));
    let written = std::fs::read_to_string(log).unwrap();
    let notices = notices(&written);
    assert_eq!(notices.len(), 1, "{written}");
    assert!(notices[0].starts_with(NOTICE) && notices[0].contains(REASON) && names_the_third_line(notices[0]), "{}", notices[0]);
}

/// The same program on the interpreter and as a native program: the same
/// answer and the same notice, and without a `try` the same stop.
///
/// Ignored because native code does not say it yet. A native program
/// answers from the fallback in silence, and stops without the file or the
/// line. Whoever builds the native half removes the `ignore`.
#[test]
#[ignore = "runs on the interpreter; native code does not name a refused recorded answer's line yet (readiness 687)"]
fn both_engines_name_the_line_of_a_refused_recorded_answer() {
    let dir = recorded(MAIN);
    let caught = |target: &str| {
        let ran = run(dir.path(), target);
        let (out, err) = said(&ran);
        assert!(ran.status.success(), "{target}: {out}\n{err}");
        (out.trim().to_string(), notices(&err).iter().map(|line| line.to_string()).collect::<Vec<_>>())
    };
    let (interpreted, native) = (caught("interp"), caught("native"));
    assert_eq!(interpreted.0, "Urgent; not triaged yet; Normal");
    assert_eq!(interpreted.1.len(), 1, "{:#?}", interpreted.1);
    assert_eq!(native, interpreted, "the same answer and the same notice on both engines");

    let stopping = recorded("agent main() -> String:\n    return name(triage(\"My printer is on fire\"))\n");
    let stop = |target: &str| {
        let ran = run(stopping.path(), target);
        let (out, err) = said(&ran);
        assert!(!ran.status.success(), "{target}: {out}\n{err}");
        let at = err.find("unusable reply: ").unwrap_or_else(|| panic!("{target} stops for the reply: {err}"));
        err[at..].lines().next().unwrap_or_default().to_string()
    };
    let (interpreted, native) = (stop("interp"), stop("native"));
    assert!(interpreted.contains(REFUSED) && names_the_third_line(&interpreted), "{interpreted}");
    assert_eq!(native, interpreted, "the same stop on both engines");
}
