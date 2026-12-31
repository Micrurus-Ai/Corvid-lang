//! A Python function that ends the process does not end the server for
//! everybody else. `os._exit` skips every handler and says nothing: it once
//! stopped `corvid serve` with an empty log, and a built server's Python
//! host with it. On both servers it now ends its own call, with an error
//! that says so, and the server goes on.
//!
//! A crash inside a Python package cannot be undone in the process it
//! happens in. The log says where it happened on both servers, and a built
//! server, whose Python is a process of its own, starts it again each time.

mod serve_support;

use std::fs;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"effect leaves:
    cost: $0.0001

import python "./python/leaver" as leaver effects: leaves:
    fn next() -> Int
    fn leave() -> Int
    fn leave_in_a_child() -> Int
    fn crash() -> Int

traces: none

server leaving:
    route GET "/next" -> json Int:
        return leaver.next()

    route GET "/leave" -> json Int:
        return leaver.leave()

    route GET "/child" -> json Int:
        return leaver.leave_in_a_child()

    route GET "/crash" -> json Int:
        return leaver.crash()
"#;

const LEAVER: &str = r#"import faulthandler
import os

count = 0


def next():
    global count
    count += 1
    return count


def leave():
    os._exit(3)


def leave_in_a_child():
    child = os.fork()
    if child == 0:
        os._exit(5)
    return os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])


def crash():
    faulthandler._sigsegv()
    return 0
"#;

struct Running {
    child: Child,
    port: u16,
    log: Arc<Mutex<String>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    fn get(&self, path: &str) -> Option<(u16, serde_json::Value)> {
        serve_support::request(self.port, "GET", path, "", &[]).map(|(status, _, answer)| (status, answer))
    }

    /// The log, once it holds `text`.
    fn log_with(&self, text: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let log = self.log.lock().unwrap().clone();
            if log.contains(text) {
                return log;
            }
            assert!(Instant::now() < deadline, "the log never said `{text}`:\n{log}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    fs::create_dir_all(dir.path().join("python")).unwrap();
    fs::write(dir.path().join("python/leaver.py"), LEAVER).unwrap();
    fs::write(dir.path().join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    dir
}

fn start(dir: &std::path::Path, built: bool) -> Running {
    let mut command = if built {
        serve_support::built_server(dir)
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
        command
    };
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY"] {
        command.env_remove(name);
    }
    command.env("CORVID_SERVE_STATE", "memory").stdin(Stdio::null()).stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let log = Arc::new(Mutex::new(String::new()));
    let (kept, mut pipe) = (log.clone(), child.stderr.take().unwrap());
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(read @ 1..) = pipe.read(&mut chunk) {
            kept.lock().unwrap().push_str(&String::from_utf8_lossy(&chunk[..read]));
        }
    });
    Running { child, port, log }
}

#[test]
fn a_function_that_ends_the_process_ends_only_its_call_on_both_servers() {
    let dir = project();
    for built in [false, true] {
        let server = start(dir.path(), built);
        assert_eq!(server.get("/next"), Some((200, serde_json::json!(1))), "built: {built}");
        let left = server.get("/leave").unwrap_or_else(|| panic!("built: {built}: no answer; the log:\n{}", server.log.lock().unwrap()));
        assert_eq!(left.0, 500, "built: {built}: {}", left.1);
        assert!(!left.1.to_string().contains("_exit"), "built: {built}: the caller is not told the program's insides: {}", left.1);
        // The same Python, with what its module held.
        assert_eq!(server.get("/next"), Some((200, serde_json::json!(2))), "built: {built}");
        let log = server.log_with("os._exit(3) was called in a server");
        assert!(!log.contains("Python host stopped"), "built: {built}:\n{log}");
        // A process Python forked still ends itself, with its own status.
        #[cfg(unix)]
        assert_eq!(server.get("/child"), Some((200, serde_json::json!(5))), "built: {built}");
    }
}

#[cfg(unix)]
#[test]
fn a_crash_in_python_is_named_in_the_log_on_both_servers() {
    let dir = project();
    let served = start(dir.path(), false);
    let _ = served.get("/crash");
    let log = served.log_with("in crash");
    assert!(log.contains("Fatal Python error: Segmentation fault"), "{log}");
    drop(served);

    // A built server's Python comes back after each crash, not only the
    // first: here three times, the later ones after a short wait.
    let built = start(dir.path(), true);
    for crash in 1..=3 {
        let crashed = built.get("/crash").expect("the server answers for its Python");
        assert_eq!(crashed.0, 500, "crash {crash}: {}", crashed.1);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match built.get("/next") {
                Some((200, count)) => break assert_eq!(count, serde_json::json!(1), "crash {crash}: Python starts afresh"),
                answered => assert!(Instant::now() < deadline, "crash {crash}: Python never came back: {answered:?}\n{}", built.log.lock().unwrap()),
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let log = built.log_with("in crash");
    assert!(log.contains("Fatal Python error: Segmentation fault"), "{log}");
}
