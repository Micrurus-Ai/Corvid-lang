//! A server's log holds no secret, on both servers. A route whose model
//! cannot be reached fails, and the failure is logged with the model's
//! address. That address carries the password of its user and, in its
//! path, the value of the provider's key, as an operator's misconfigured
//! address might. Neither reaches the log of `corvid serve` or of the
//! built server, from start to stop.
//!
//! A built server once logged what its runners said, and its own start-up
//! errors, with no replacement pass: only `corvid serve` replaced secrets.
#![cfg(unix)]

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

const PASSWORD: &str = "fake-password-in-a-built-log";
const KEY: &str = "fake-key-in-a-built-log";

const PROGRAM: &str = r#"traces: none

prompt summarize(notes: String) -> String:
    """
    Summarize: {notes}
    """

server notes_app:
    route GET "/summary" -> json String:
        return summarize("Buy milk.")
"#;

/// A model address nothing answers at, carrying a password and the key.
fn model() -> String {
    format!("openai-compat:http://app:{PASSWORD}@127.0.0.1:1/{KEY}/v1:local-model")
}

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_MODEL", model())
        .env("OPENAI_COMPAT_API_KEY", KEY)
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_SERVE_STATE")
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
}

/// Everything `command`'s server wrote to its log, from its start to its
/// stop, after one request to the failing route.
fn whole_log(command: &mut Command) -> String {
    let (mut child, port) = serve_support::serve_on_its_own_port(command);
    let answer = serve_support::request(port, "GET", "/summary", "", &[]);
    assert!(matches!(answer, Some((status, _, _)) if status >= 500), "the route fails: {answer:?}");
    let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    let _ = child.wait();
    let mut said = String::new();
    if let Some(mut err) = child.stderr.take() {
        use std::io::Read;
        let _ = err.read_to_string(&mut said);
    }
    said
}

#[test]
fn a_failure_s_secrets_reach_neither_server_s_log() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("main.cor"), PROGRAM).unwrap();

    let served_data = root.join("served");
    std::fs::create_dir_all(&served_data).unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(&root);
    let from_serve = whole_log(settings(&mut serve, &served_data));

    let built_data = root.join("built");
    std::fs::create_dir_all(&built_data).unwrap();
    let _ = serve_support::built_server(&root);
    let mut built = Command::new(root.join("target").join("server").join("main_server"));
    built.env("CORVID_PORT", "0").current_dir(&root);
    let from_built = whole_log(settings(&mut built, &built_data));

    for (server, log) in [("corvid serve", &from_serve), ("the built server", &from_built)] {
        assert!(log.contains("127.0.0.1:1"), "{server} logged the failure with its address, so the check reads a real line:\n{log}");
        assert!(!log.contains(PASSWORD), "{server} logged the address's password:\n{log}");
        assert!(!log.contains(KEY), "{server} logged the provider's key:\n{log}");
    }
}
