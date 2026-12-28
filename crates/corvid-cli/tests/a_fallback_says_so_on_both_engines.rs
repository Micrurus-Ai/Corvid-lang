//! When a `try ... else` fallback answers a question nobody recorded an
//! answer for, Corvid says so on standard error, with the question and the
//! line to paste: on the interpreter, in a native program, under
//! `corvid serve` and in a built server's log, in the same words. Native
//! code used to say nothing, so on a built server an item was stored with
//! the fallback's answer and nobody was told why or what to add
//! (readiness 661).

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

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

agent label_again(message: String) -> String:
    return try name(triage(message)) on error retry 2 times backoff linear 0 else "not triaged yet"
"#;

/// One answer is recorded: "The site is down" is Urgent.
const ANSWER: &str = r#"{"asked": "Label this ticket Low, Normal or Urgent: \"The site is down\"", "answer": {"variant": "Urgent"}}"#;

const NOTICE: &str = "corvid: answered by a `try ... else` fallback: prompt `triage` has no recorded answer for what it asked.";

fn project(main: &str, rest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"desk\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join(main).parent().unwrap()).unwrap();
    std::fs::write(dir.path().join(main), format!("{PROMPT}\n{rest}")).unwrap();
    std::fs::create_dir_all(dir.path().join("answers")).unwrap();
    std::fs::write(dir.path().join("answers").join("triage.jsonl"), format!("{ANSWER}\n")).unwrap();
    dir
}

fn without_keys(mut command: Command) -> Command {
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command
}

/// The lines of `err` that tell of a fallback, each with the question and
/// the line to paste that follow it, in order.
fn notices(err: &str) -> Vec<String> {
    let lines: Vec<&str> = err.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("corvid: answered by"))
        .map(|(at, _)| lines[at..(at + 5).min(lines.len())].join("\n"))
        .collect()
}

#[test]
fn a_fallback_says_so_alike_on_the_interpreter_and_in_native_code() {
    let dir = project(
        "src/main.cor",
        "agent main() -> String:\n    return label(\"The site is down\") + \"; \" + label(\"My printer is on fire\") + \"; \" + label_again(\"The lights are out\")\n",
    );
    let run = |target: &str| {
        let out = without_keys(Command::new(env!("CARGO_BIN_EXE_corvid"))).args(["run", "--target", target]).current_dir(dir.path()).output().unwrap();
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
        assert!(out.status.success(), "{target}: the fallbacks answered, so the run finishes:\n{stdout}\n{stderr}");
        (stdout, notices(&stderr))
    };
    let (interpreted, native) = (run("interp"), run("native"));
    assert_eq!(interpreted.0.trim(), "Urgent; not triaged yet; not triaged yet");
    assert_eq!(native, interpreted, "the same answer and the same notices on both engines");
    // One notice for each question a fallback answered, even after
    // retries, and none for the question that had an answer.
    assert_eq!(native.1.len(), 2, "{:#?}", native.1);
    assert!(native.1[0].starts_with(NOTICE) && native.1[0].contains("My printer is on fire") && native.1[0].contains("add this line to"), "{}", native.1[0]);
    assert!(native.1[1].contains("The lights are out"), "{}", native.1[1]);
    assert!(native.1.iter().all(|notice| !notice.contains("The site is down")), "{:#?}", native.1);
}

/// A server's standard error, written to a file so a full pipe never
/// blocks it, read once the server has stopped.
fn log_of(command: &mut Command, dir: &Path, name: &str) -> (std::process::Child, u16, std::path::PathBuf) {
    let path = dir.join(name);
    command.stderr(Stdio::from(std::fs::File::create(&path).unwrap()));
    let (child, port) = serve_support::serve_on_its_own_port(command);
    (child, port, path)
}

/// `notice` with the answers file named from `answers/` on. A built
/// server reads the copy of `answers/` its build put beside the program in
/// `target/bin`, and rightly names that copy, the file it will read, where
/// `corvid serve` names the project's own (readiness 673).
fn without_folder(notice: &str) -> String {
    let opening = "add this line to `";
    let Some(start) = notice.find(opening).map(|at| at + opening.len()) else { return notice.to_string() };
    let end = start + notice[start..].find('`').expect("the file's closing quote");
    let file = &notice[start..end];
    // The path is written with the platform's separator.
    let folder = format!("answers{}", std::path::MAIN_SEPARATOR);
    let from = file.rfind(&folder).unwrap_or_else(|| panic!("a file in {folder}: {file}"));
    format!("{}{}{}", &notice[..start], &file[from..], &notice[end..])
}

#[test]
fn a_built_servers_log_says_a_fallback_answered_as_corvid_serve_does() {
    let dir = project(
        "main.cor",
        "server desk:\n    route GET \"/unseen\" -> json String:\n        return label(\"My printer is on fire\")\n",
    );
    let mut served = without_keys(Command::new(env!("CARGO_BIN_EXE_corvid")));
    served.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let mut built = without_keys(serve_support::built_server(dir.path()));
    let mut answers = Vec::new();
    for (command, name) in [(&mut served, "served.log"), (&mut built, "built.log")] {
        let (mut child, port, log) = log_of(command, dir.path(), name);
        let answer = serve_support::request(port, "GET", "/unseen", "", &[]).map(|(status, _, body)| (status, body));
        let _ = child.kill();
        let _ = child.wait();
        let said = notices(&std::fs::read_to_string(log).unwrap()).iter().map(|notice| without_folder(notice)).collect::<Vec<_>>();
        answers.push((answer, said));
    }
    assert_eq!(answers[0].0, Some((200, serde_json::json!("not triaged yet"))), "the route's own fallback answers");
    assert_eq!(answers[1], answers[0], "the same answer and the same notice from both servers");
    assert_eq!(answers[1].1.len(), 1, "{:#?}", answers[1].1);
    assert!(answers[1].1[0].starts_with(NOTICE) && answers[1].1[0].contains("add this line to"), "{}", answers[1].1[0]);
}
