//! What a Python function prints reaches the server's own output on both
//! servers: its `print()` the server's standard output, and what it writes
//! to `sys.stderr` the server's error stream. A built server's Python host
//! used to close its standard output after its first line and drop its
//! error stream, so a function that printed lost what it printed. Later it
//! stopped reading at the first line that was not UTF-8, which a C library
//! or a program Python starts may write past `sys.stderr`.
//!
//! A program started by a command or built is held to the same: Python
//! keeps what it prints to a pipe until its buffer is full, and nothing
//! ever emptied it, so a plain `print()` was lost unless a person was
//! looking at a terminal.

mod serve_support;

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"effect talks:
    cost: $0.0001

import python "./python/talker" as talker effects: talks:
    fn greet(name: String) -> Int

traces: none

server talking:
    route GET "/greet" -> json Int:
        return talker.greet("ana")
"#;

const TALKER: &str = r#"import os
import sys


def greet(name):
    os.write(2, b"caf\xe9 in an old encoding\n")
    print("hello from python, " + name)
    print("a warning from python", file=sys.stderr)
    return 7
"#;

/// A server and what it has written to each stream so far.
struct Running {
    child: Child,
    port: u16,
    stdout: Arc<Mutex<String>>,
    stderr: Arc<Mutex<String>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn gather(mut pipe: impl Read + Send + 'static) -> Arc<Mutex<String>> {
    let said = Arc::new(Mutex::new(String::new()));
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

fn start(command: &mut Command) -> Running {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY"] {
        command.env_remove(name);
    }
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("the server starts");
    let stderr = gather(child.stderr.take().unwrap());
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    let port = loop {
        let mut line = String::new();
        if lines.read_line(&mut line).unwrap_or(0) == 0 {
            let _ = child.kill();
            panic!("the server stopped before it listened: {}", stderr.lock().unwrap());
        }
        if let Some(address) = line.trim().strip_prefix("corvid serve: listening on http://").or_else(|| line.trim().strip_prefix("listening: http://")) {
            break address.rsplit(':').next().and_then(|port| port.parse().ok()).expect("a port");
        }
    };
    let stdout = gather(lines);
    Running { child, port, stdout, stderr }
}

/// Ask once, then wait for both lines to arrive, and say what was seen.
fn greet_and_listen(server: &Running) -> (u16, serde_json::Value, bool, bool) {
    let (status, _, answer) = serve_support::request(server.port, "GET", "/greet", "", &[]).expect("an answer");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let printed = server.stdout.lock().unwrap().contains("hello from python, ana");
        let warned = server.stderr.lock().unwrap().contains("a warning from python");
        if (printed && warned) || Instant::now() > deadline {
            return (status, answer, printed, warned);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn what_python_prints_reaches_the_servers_output_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/talker.py"), TALKER).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();

    let served = start(Command::new(env!("CARGO_BIN_EXE_corvid")).args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path()));
    let from_serve = greet_and_listen(&served);
    drop(served);

    let built = start(serve_support::built_server(dir.path()).env("CORVID_SERVE_STATE", "memory"));
    let from_built = greet_and_listen(&built);

    assert_eq!(from_serve, (200, serde_json::json!(7), true, true), "corvid serve answers and passes on what Python printed");
    assert_eq!(from_built, from_serve, "the built server answers and passes on what Python printed as corvid serve does");
}

/// `print()` reaches the output of a program run by a command and of a
/// built one, when that output is a pipe: a whole line, and a line the
/// function did not end.
#[test]
fn what_python_prints_reaches_a_programs_output_on_both_engines() {
    const MAIN: &str = r#"import python "./python/printer" as printer effects: pure:
    fn count() -> Int

agent main() -> Int:
    return printer.count()
"#;
    const PRINTER: &str = r#"def count():
    print("a whole line")
    print("a line not ended", end=" ")
    return 7
"#;
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/printer.py"), PRINTER).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    let said = |command: &mut Command| {
        for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "PYTHONUNBUFFERED"] {
            command.env_remove(name);
        }
        let output = command.current_dir(dir.path()).stdin(Stdio::null()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
    };
    let corvid = env!("CARGO_BIN_EXE_corvid");
    let interpreted = said(Command::new(corvid).args(["run", "--target", "interp", "main.cor"]));
    said(Command::new(corvid).args(["build", "main.cor"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE"));
    let built = said(&mut Command::new(dir.path().join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" })));
    assert!(interpreted.contains("a whole line\na line not ended 7\n"), "corvid run: {interpreted}");
    assert!(built.contains("a whole line\na line not ended 7\n"), "the built program: {built}");
}
