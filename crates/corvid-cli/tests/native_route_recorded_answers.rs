//! A built server answers a prompt from its project's recorded answers, as
//! `corvid serve` answers it from `[models] answers = "recorded"`: from the
//! folder `CORVID_RECORDED_ANSWERS_DIR` names, or with none named, from the
//! `answers/` its build placed beside it. Told `CORVID_ANSWERS=live` with no
//! model named, its prompt fails and the log says how to choose
//! (`docs/reference/recorded-answers.md`, "A built program or server").

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"];
const MODEL_SETTINGS: &[&str] = &["CORVID_ANSWERS", "CORVID_MODEL", "CORVID_TEST_MOCK_LLM", "CORVID_RECORDED_ANSWERS_DIR", "CORVID_UNRECORDED_MODEL"];

const NOTES: &str = r#"traces: none

prompt summarize(notes: String) -> String:
    """
    Summarize: {notes}
    """

server notes:
    route GET "/summary" -> json String:
        return summarize("Buy milk.")
"#;

const ANSWER: &str = r#"{"asked": "Summarize: \"Buy milk.\"", "answer": "Milk is on the list."}"#;

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn get(addr: &str, path: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(60))).expect("read timeout");
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").expect("write request");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read answer");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().and_then(|line| line.split_whitespace().nth(1)).and_then(|code| code.parse().ok()).expect("status line");
    (status, body.to_string())
}

fn without_model_settings(command: &mut Command) -> &mut Command {
    for name in PROVIDER_KEYS.iter().chain(MODEL_SETTINGS) {
        command.env_remove(name);
    }
    command
}

/// Starts the built server with `env`, its log written to `log`.
fn start_built(dir: &Path, env: &[(&str, &Path)], log: &Path) -> (ChildGuard, String) {
    let binary = dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" });
    let mut command = Command::new(&binary);
    without_model_settings(&mut command).env("CORVID_PORT", "0").current_dir(dir).stderr(Stdio::from(std::fs::File::create(log).unwrap()));
    for (name, value) in env {
        command.env(name, value);
    }
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    (ChildGuard(child), format!("127.0.0.1:{port}"))
}

#[test]
fn a_built_server_answers_from_its_projects_recorded_answers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("corvid.toml"), "name = \"notes\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let source = dir.path().join("src").join("main.cor");
    std::fs::write(&source, NOTES).unwrap();
    let answers = dir.path().join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    std::fs::write(answers.join("summarize.jsonl"), format!("{ANSWER}\n")).unwrap();

    let built = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("build")
        .arg(&source)
        .arg("--target=server")
        .current_dir(dir.path())
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build");
    assert!(built.status.success(), "server build failed:\n{}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));

    let (served, port) = serve_support::serve_on_its_own_port(without_model_settings(Command::new(env!("CARGO_BIN_EXE_corvid")).arg("serve").arg(&source).arg("--listen").arg("127.0.0.1:0").current_dir(dir.path())));
    let _served = ChildGuard(served);
    let served = get(&format!("127.0.0.1:{port}"), "/summary");
    assert_eq!(served.0, 200, "`corvid serve` answers from the recordings: {served:?}");

    // Started with the directory, the built server answers as serve does.
    let log = dir.path().join("with-answers.log");
    let (_built, addr) = start_built(dir.path(), &[("CORVID_RECORDED_ANSWERS_DIR", &answers)], &log);
    let answered = get(&addr, "/summary");
    assert_eq!(answered, served, "the built server answers from the recordings as `corvid serve` does");
    assert!(answered.1.contains("Milk is on the list."), "{answered:?}");

    // Started with no directory, it answers from the recordings its build
    // placed beside it, as its project says
    // (docs/proposals/a-built-program-follows-its-answers-line.md).
    let log = dir.path().join("beside.log");
    let (built, addr) = start_built(dir.path(), &[], &log);
    assert_eq!(get(&addr, "/summary"), served, "the built server follows its project's answers line");
    drop(built);

    // Told by name to ask a live model, with none named, the prompt fails
    // and the log says how to choose.
    let log = dir.path().join("live.log");
    let (built, addr) = start_built(dir.path(), &[("CORVID_ANSWERS", Path::new("live"))], &log);
    let (status, body) = get(&addr, "/summary");
    assert_eq!(status, 500, "{body}");
    drop(built);
    let logged = std::fs::read_to_string(&log).unwrap();
    assert!(logged.contains("CORVID_RECORDED_ANSWERS_DIR names that directory"), "the log names how a built server reads recordings: {logged}");
}
