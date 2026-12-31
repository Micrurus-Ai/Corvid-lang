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

/// A Python function that writes the values of variables named like a
/// secret to the error stream, in each of the ways a careless debugging
/// line might: `print`, `logging`, the stream's bytes, a traceback, and a
/// thread of its own.
const TALKER: &str = r#"import logging
import os
import sys
import threading
import traceback


def greet(name):
    key = os.environ["TALKER_API_KEY"]
    print("talking with key " + key, file=sys.stderr, flush=True)
    print("searching with key " + os.environ["SEARCH_QUERY_KEY_PLAIN"], file=sys.stderr, flush=True)
    print(os.environ["TALKER_SIGNING_KEY"], file=sys.stderr)
    print("tidied " + os.environ["TALKER_SIGNING_KEY"].strip(), file=sys.stderr)
    logging.warning("logging with key %s", key)
    sys.stderr.buffer.write(b"bytes with key " + key.encode() + b"\n")
    sys.stderr.buffer.flush()
    try:
        raise ValueError("raised with key " + key)
    except ValueError:
        traceback.print_exc()
    other = threading.Thread(target=lambda: print("thread with key " + key, file=sys.stderr))
    other.start()
    other.join()
    print("part one, ", end="", file=sys.stderr, flush=True)
    print("part two", file=sys.stderr)
    print("caf\u00e9 \udce9", file=sys.stderr)
    sys.stderr.write("x" * 70000)
    print(" the last line", file=sys.stderr)
    return 7
"#;

const TALKER_KEY: &str = "fake-talker-key-in-a-log";

/// A key of several lines, as a signing key is. It is recognised only
/// when the log is handed the whole of it at once. It ends in a line
/// break, as a key read from a file does: `print` hands the log the key
/// without that break, and the key was then not recognised.
const SIGNING_KEY: &str = "-----FAKE KEY-----\nfake-second-line-in-a-log\nfake-third-line-in-a-log\n-----END FAKE KEY-----\n";

/// A key written inside an address's query, encoded there; the variable
/// holding the address is not named like a secret, so only the address
/// rule finds it.
const SEARCH_URL: &str = "https://search.example/v1?api_key=fake%2Dsearch-key-in-a-log&page=2";
const SEARCH_KEY: &str = "fake-search-key-in-a-log";

/// Everything the server `command` starts wrote to its log around one
/// request that calls Python.
fn python_log(command: &mut Command) -> String {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY"] {
        command.env_remove(name);
    }
    command
        .env("CORVID_SERVE_STATE", "memory")
        .env("TALKER_API_KEY", TALKER_KEY)
        .env("TALKER_SIGNING_KEY", SIGNING_KEY)
        .env("SEARCH_URL", SEARCH_URL)
        // What Python is given to print: the key decoded, under a name the
        // secret-names rule does not read.
        .env("SEARCH_QUERY_KEY_PLAIN", SEARCH_KEY)
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(command);
    // Read as it comes: more is written than a pipe holds.
    let mut err = child.stderr.take().expect("the server's log");
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut said = Vec::new();
        let _ = err.read_to_end(&mut said);
        String::from_utf8_lossy(&said).into_owned()
    });
    let answer = serve_support::request(port, "GET", "/greet", "", &[]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    let _ = child.wait();
    let said = reader.join().unwrap();
    assert!(matches!(answer, Some((200, _, _))), "the route answers: {answer:?}");
    said
}

/// What a Python function writes to its error stream reaches the log of
/// either server with every secret in it replaced, whichever way Python
/// wrote it. `corvid serve` runs Python inside its own process, and a
/// built server in a host whose stream it relays.
#[test]
fn what_python_writes_to_its_error_stream_holds_no_secret_on_either_server() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("main.cor"), PYTHON_PROGRAM).unwrap();
    std::fs::create_dir_all(root.join("python")).unwrap();
    std::fs::write(root.join("python/talker.py"), TALKER).unwrap();
    std::fs::write(root.join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();

    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(root);
    let from_serve = python_log(&mut serve);
    let from_built = python_log(&mut serve_support::built_server(root));

    for (server, log) in [("corvid serve", &from_serve), ("the built server", &from_built)] {
        // The long line is shown as its length.
        let shown = log.replace(&"x".repeat(70000), "<70000 x>");
        for line in ["talking", "searching", "logging", "bytes", "raised", "thread"] {
            assert!(log.contains(&format!("{line} with key <redacted>")), "{server} passed on what Python wrote ({line}), with the key hidden:\n{shown}");
        }
        for part in [TALKER_KEY, SEARCH_KEY, "fake-second-line-in-a-log", "fake-third-line-in-a-log"] {
            assert!(!log.contains(part), "{server} logged a key ({part}):\n{shown}");
        }
        assert!(log.contains("Traceback (most recent call last)"), "{server} passed on the traceback:\n{shown}");
        assert!(log.contains("part one, part two\n"), "{server} kept a line written in two parts whole:\n{shown}");
        assert!(log.contains("café \\udce9\n"), "{server} wrote what is not text as Python escapes it:\n{shown}");
        assert!(log.contains(&"x".repeat(70000)) && log.contains(" the last line\n"), "{server} passed on a very long line:\n{shown}");
    }
}
