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

const PYTHON_PROGRAM: &str = r#"effect talks:
    cost: $0.0001

import python "./python/talker" as talker effects: talks:
    fn greet(name: String) -> Int

traces: none

server talking:
    route GET "/greet" -> json Int:
        return talker.greet("ana")
"#;

/// A Python function that writes the value of a variable named like a
/// secret to the error stream, as a careless debugging line might.
const TALKER: &str = r#"import os
import sys


def greet(name):
    print("talking with key " + os.environ["TALKER_API_KEY"], file=sys.stderr, flush=True)
    print("searching with key " + os.environ["SEARCH_QUERY_KEY_PLAIN"], file=sys.stderr, flush=True)
    return 7
"#;

const TALKER_KEY: &str = "fake-talker-key-in-a-built-log";

/// A key written inside an address's query, encoded there; the variable
/// holding the address is not named like a secret, so only the address
/// rule finds it.
const SEARCH_URL: &str = "https://search.example/v1?api_key=fake%2Dsearch-key-in-a-built-log&page=2";
const SEARCH_KEY: &str = "fake-search-key-in-a-built-log";

/// What a built server's own process writes to its log hides the value of
/// every variable named like a secret, by the rule the runtime's log
/// follows. Its Python host's error stream is relayed through that log.
///
/// Built server only: `corvid serve` runs Python inside its own process,
/// whose error stream reaches the log unread, which is filed to be made
/// the same.
#[test]
fn a_built_server_s_log_hides_a_variable_named_like_a_secret() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("main.cor"), PYTHON_PROGRAM).unwrap();
    std::fs::create_dir_all(root.join("python")).unwrap();
    std::fs::write(root.join("python/talker.py"), TALKER).unwrap();
    std::fs::write(root.join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    let mut built = serve_support::built_server(root);
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY"] {
        built.env_remove(name);
    }
    built
        .env("CORVID_SERVE_STATE", "memory")
        .env("TALKER_API_KEY", TALKER_KEY)
        .env("SEARCH_URL", SEARCH_URL)
        // What Python is given to print: the key decoded, under a name the
        // secret-names rule does not read.
        .env("SEARCH_QUERY_KEY_PLAIN", SEARCH_KEY)
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut built);
    let answer = serve_support::request(port, "GET", "/greet", "", &[]);
    assert!(matches!(answer, Some((200, _, _))), "the route answers: {answer:?}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    let _ = child.wait();
    let mut said = String::new();
    if let Some(mut err) = child.stderr.take() {
        use std::io::Read;
        let _ = err.read_to_string(&mut said);
    }
    assert!(said.contains("talking with key <redacted>"), "the built server relayed what Python wrote, with the key hidden:\n{said}");
    assert!(!said.contains(TALKER_KEY), "the built server logged the key:\n{said}");
    assert!(said.contains("searching with key <redacted>"), "a key in an address's query is hidden too, decoded:\n{said}");
    assert!(!said.contains(SEARCH_KEY), "the built server logged the key from an address:\n{said}");
}
