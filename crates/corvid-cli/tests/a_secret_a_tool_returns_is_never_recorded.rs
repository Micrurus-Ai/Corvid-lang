//! An imported Python function declared to return a `Secret` answers with
//! the secret's text. The call fails, because no JSON makes a `Secret`, and
//! nothing the program leaves behind holds the text: not the trace, the
//! output or the server's log. `corvid run`, a replay of it and
//! `corvid serve` are each tried. A built program is not: `corvid build`
//! refuses such a call by name.

mod serve_support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const TEXT: &str = "obviously-fake-password";

const PROGRAM: &str = r#"import python "./vault" as vault effects: pure:
    fn login() -> Option<Login>
    fn account() -> Account

type Login:
    name: String
    password: Secret

type Account:
    name: String
    password: Option<Secret>

traces:
    location: "runs"
    keep: 24 hours

agent signed_in() -> String:
    account = vault.account()
    return match vault.login():
        Some(login) -> account.name + login.name
        None -> account.name

agent main() -> String:
    return signed_in()

server desk:
    route GET "/login" -> json String:
        return signed_in()
"#;

fn vault() -> String {
    format!(
        "def login():\n    return {{'name': 'ana', 'password': '{TEXT}'}}\n\n\ndef account():\n    return {{'name': 'ben', 'password': None, 'pasword': '{TEXT}'}}\n"
    )
}

fn corvid(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(root).stdin(Stdio::null());
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "CORVID_TRACE_PATH", "CORVID_REPLAY_TRACE_PATH"] {
        command.env_remove(name);
    }
    command
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// Every file under `folder`, but the Python that holds the text.
fn files(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && path.file_name().unwrap() != "__pycache__" {
            files(&path, found);
        } else if path.is_file() && path.extension() != Some("py".as_ref()) {
            found.push((path.display().to_string(), String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned()));
        }
    }
}

/// Asserts that no file the program left holds the text, and gives the
/// traces of the runs that called Python.
fn traces_without_the_text(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    files(root, &mut found);
    for (path, text) in &found {
        assert!(!text.contains(TEXT), "{path} holds it:\n{text}");
    }
    found.retain(|(path, text)| path.ends_with(".jsonl") && text.contains("python:./vault.login"));
    found
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    fs::write(dir.path().join("vault.py"), vault()).unwrap();
    dir
}

#[test]
fn a_run_and_its_replay_hold_no_secret_python_answered() {
    let dir = project();
    let run = corvid(dir.path(), &["run", "main.cor"]).output().unwrap();
    let told = said(&run);
    assert!(!run.status.success() && told.contains("unusable reply: tool `python:./vault.login`"), "{told}");
    assert!(!told.contains(TEXT), "{told}");

    let traces = traces_without_the_text(dir.path());
    let [(path, trace)] = &traces[..] else { panic!("one trace: {traces:?}") };
    assert!(trace.contains("\"ben\""), "the answer that fits is recorded: {trace}");

    let replay = said(&corvid(dir.path(), &["replay", path]).output().unwrap());
    assert!(replay.contains("unusable reply: tool `python:./vault.login`"), "{replay}");
    assert!(!replay.contains(TEXT), "{replay}");
}

#[test]
fn a_server_leaves_no_secret_python_answered() {
    let dir = project();
    let log = dir.path().join("server.log");
    let mut serve = corvid(dir.path(), &["serve", "main.cor", "--listen", "127.0.0.1:0"]);
    serve.env("CORVID_SERVE_DATA_DIR", dir.path().join("data")).stderr(Stdio::piped());
    fs::create_dir_all(dir.path().join("data")).unwrap();
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut serve);
    let answer = serve_support::request(port, "GET", "/login", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    if let Some(mut err) = child.stderr.take() {
        let mut said = String::new();
        std::io::Read::read_to_string(&mut err, &mut said).unwrap();
        fs::write(&log, said).unwrap();
    }
    let (status, _, body) = answer.expect("an answer");
    assert!(status >= 500, "{status} {body}");
    assert!(!body.to_string().contains(TEXT), "{body}");
    let traces = traces_without_the_text(dir.path());
    assert_eq!(traces.len(), 1, "the request is one traced run: {traces:?}");
}
