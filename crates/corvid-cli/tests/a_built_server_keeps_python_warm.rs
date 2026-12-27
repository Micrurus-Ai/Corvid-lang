//! A Python module keeps what it holds between requests on both servers
//! (`docs/proposals/a-built-server-keeps-python-warm.md`). `corvid serve`
//! holds one Python for the whole server; a built server keeps one Python
//! host that answers every route runner, so the same counter answers 1, 2,
//! 3 on both, where a built server that started Python for each request
//! answered 1, 1, 1. The host's token never reaches the server's log, and
//! a recorded request replays without reaching Python.

mod serve_support;

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const PROGRAM: &str = r#"effect counts_calls:
    cost: $0.0001

import python "./python/counter" as counter effects: counts_calls:
    fn next() -> Int

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server counting:
    route GET "/next" -> json Int:
        return counter.next()
"#;

/// A module that counts the calls it has answered since it was imported.
const COUNTER: &str = "count = 0\n\n\ndef next():\n    global count\n    count += 1\n    return count\n";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/counter.py"), COUNTER).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    dir
}

fn without_named_python(command: &mut Command) {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "CORVID_TRACE_PATH", "CORVID_REPLAY_TRACE_PATH"] {
        command.env_remove(name);
    }
}

/// What a server writes to its error stream, gathered as it runs.
fn gather_stderr(server: &mut std::process::Child) -> Arc<Mutex<String>> {
    let said = Arc::new(Mutex::new(String::new()));
    let mut pipe = server.stderr.take().expect("the server's error stream");
    let kept = said.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(read) = pipe.read(&mut chunk) {
            if read == 0 {
                break;
            }
            kept.lock().unwrap().push_str(&String::from_utf8_lossy(&chunk[..read]));
        }
    });
    said
}

/// Three requests' answers and the run that served each.
fn count_three_times(port: u16) -> Vec<(u16, serde_json::Value, String)> {
    (0..3)
        .map(|_| {
            let (status, headers, answer) = serve_support::request(port, "GET", "/next", "", &[]).expect("an answer");
            let run = headers.iter().find(|(name, _)| name == "corvid-run").map(|(_, run)| run.clone()).expect("the run that served it");
            (status, answer, run)
        })
        .collect()
}

/// Whether `text` holds a run of 64 hex digits, the shape of the host's token.
fn holds_a_token(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_hexdigit()).any(|word| word.len() >= 64)
}

fn corvid() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

fn replay(dir: &Path, trace: &Path) -> std::process::Output {
    let mut command = Command::new(corvid());
    command.args(["replay", trace.to_str().unwrap(), "--source", "main.cor"]).current_dir(dir).stdin(Stdio::null());
    without_named_python(&mut command);
    // Python is out of reach: a replay answers from its recording.
    command.env("CORVID_PYTHON_LIBRARY", dir.join("no-python-here.so")).env("CORVID_PYTHON_PLUGIN", dir.join("no-plugin-here"));
    command.output().unwrap()
}

#[test]
fn a_python_module_keeps_its_state_between_requests_on_both_servers() {
    let dir = project();
    let root = dir.path();
    let mut answered = Vec::new();
    for built in [false, true] {
        let traces = tempfile::tempdir().unwrap();
        let mut command = if built {
            serve_support::built_server(root)
        } else {
            let mut command = Command::new(corvid());
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(root);
            command
        };
        without_named_python(&mut command);
        command.stdin(Stdio::null()).env("CORVID_TEST_TRACE_DIR", traces.path()).stderr(Stdio::piped());
        let (mut server, port) = serve_support::serve_on_its_own_port(&mut command);
        let said = gather_stderr(&mut server);
        let counts = count_three_times(port);

        // The second request's recording replays to its answer with Python
        // out of reach, and the server it came from counted nothing for it.
        let second = traces.path().join(format!("{}.jsonl", counts[1].2));
        let replayed = replay(root, &second);
        let replayed_said = format!("{}{}", String::from_utf8_lossy(&replayed.stdout), String::from_utf8_lossy(&replayed.stderr));
        assert!(replayed.status.success(), "the replay: {replayed_said}");
        assert!(replayed_said.contains('2'), "the replay answers what was recorded: {replayed_said}");
        let (_, _, after) = serve_support::request(port, "GET", "/next", "", &[]).expect("an answer after the replay");

        let _ = server.kill();
        let _ = server.wait();
        let log = said.lock().unwrap().clone();
        assert!(!holds_a_token(&log), "the server's log holds the Python host's token: {log}");
        answered.push((counts.into_iter().map(|(status, answer, _)| (status, answer)).collect::<Vec<_>>(), after));
    }
    let (built, served) = (answered.pop().unwrap(), answered.pop().unwrap());
    let one_two_three: Vec<(u16, serde_json::Value)> = (1..=3).map(|n| (200, serde_json::json!(n))).collect();
    assert_eq!(served.0, one_two_three, "corvid serve");
    assert_eq!(built.0, one_two_three, "the built server");
    assert_eq!(served.1, serde_json::json!(4), "corvid serve after the replay");
    assert_eq!(built.1, serde_json::json!(4), "the built server after the replay");
}

/// The counter program with an action that counts too, for a person who
/// signed in, so a call that asks for a receipt runs as a durable run.
const PROGRAM_WITH_A_RUN: &str = r#"effect counts_calls:
    cost: $0.0001

import python "./python/counter" as counter effects: counts_calls:
    fn next() -> Int

identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        counter: "count"

action count_once() -> Int requires authenticated:
    return counter.next()

traces: none

server counting:
    retries answered for: 24 hours
    route GET "/next" -> json Int:
        return counter.next()
"#;

/// A durable run, started by `Prefer: respond-async`, reaches the same
/// Python as the routes on both servers: a request, a run and a request
/// count 1, 2, 3, where a run with a Python of its own would count 1.
#[test]
fn a_durable_run_shares_the_routes_python_on_both_servers() {
    let dir = project();
    let root = dir.path();
    fs::write(root.join("main.cor"), PROGRAM_WITH_A_RUN).unwrap();
    let mut answered = Vec::new();
    for built in [false, true] {
        let data = root.join(if built { "built-data" } else { "served-data" });
        fs::create_dir_all(&data).unwrap();
        let person = serve_support::seed_actor(&data, "ana", "counter");
        let mut command = if built {
            serve_support::built_server(root)
        } else {
            let mut command = Command::new(corvid());
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(root);
            command
        };
        without_named_python(&mut command);
        command
            .stdin(Stdio::null())
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
        let (mut server, port) = serve_support::serve_on_its_own_port(&mut command);

        let first = serve_support::request(port, "GET", "/next", "", &[]).expect("an answer").2;
        let asked = serve_support::with(&person, ("Prefer", "respond-async"));
        let (status, _, receipt) = serve_support::request(port, "POST", "/actions/count_once", "{}", &asked).expect("a receipt");
        assert_eq!(status, 202, "a call that asks for a receipt is given one: {receipt}");
        let run = receipt["run"].as_str().expect("the run's ID").to_string();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let ran = loop {
            let read = serve_support::request(port, "GET", &format!("/runs/{run}"), "", &person).expect("the run").2;
            if read["state"] != "running" || std::time::Instant::now() > deadline {
                break read;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let last = serve_support::request(port, "GET", "/next", "", &[]).expect("an answer").2;
        let _ = server.kill();
        let _ = server.wait();
        answered.push((first, ran["state"].clone(), ran["result"]["body"].clone(), last));
    }
    let counted = (serde_json::json!(1), serde_json::json!("succeeded"), serde_json::json!(2), serde_json::json!(3));
    assert_eq!(answered[0], counted, "corvid serve");
    assert_eq!(answered[1], counted, "the built server");
}

/// A program that imports no Python starts no host: it builds and serves
/// as before, with no Python on the machine at all.
#[test]
fn a_server_with_no_python_import_starts_no_host() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("main.cor"), "traces: none\n\nserver plain:\n    route GET \"/hello\" -> json String:\n        return \"hello\"\n").unwrap();
    let mut command = serve_support::built_server(root);
    without_named_python(&mut command);
    command.stdin(Stdio::null()).stderr(Stdio::piped()).env("CORVID_PYTHON_LIBRARY", root.join("no-python-here.so"));
    let (mut server, port) = serve_support::serve_on_its_own_port(&mut command);
    let said = gather_stderr(&mut server);
    let (status, _, answer) = serve_support::request(port, "GET", "/hello", "", &[]).expect("an answer");
    let _ = server.kill();
    let _ = server.wait();
    assert_eq!((status, answer), (200, serde_json::json!("hello")));
    assert!(!said.lock().unwrap().contains("Python host"), "a server with no Python import spoke of a Python host: {}", said.lock().unwrap());
}
