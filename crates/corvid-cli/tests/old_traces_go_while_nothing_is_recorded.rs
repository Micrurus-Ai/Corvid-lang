//! A program that says `keep: 24 hours` keeps no trace longer, on either
//! server, whatever the server's environment asks about recording.
//!
//! Turning recording off, or naming a file for it, once turned off the
//! deleting too: what people had typed stayed in the program's folder for
//! as long as the server ran that way.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, SystemTime};

const PROGRAM: &str = r#"traces:
    location: "kept"
    keep: 24 hours

server app:
    route GET "/hello" -> json String requires anyone:
        return "hello"
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Start the server with `asked` in its environment, ask it once, and stop
/// it. A built server clears the folder in the process it starts for a
/// request.
fn ask_once(mut command: Command, dir: &Path, asked: (&str, &str)) {
    for name in ["CORVID_TRACE_DISABLE", "CORVID_TRACE_PATH"] {
        command.env_remove(name);
    }
    command.env(asked.0, asked.1).env("CORVID_SERVE_DATA_DIR", dir.join("state"));
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let _running = Running(child);
    let (status, _, body) = serve_support::request(port, "GET", "/hello", "", &[]).expect("the server answers");
    assert_eq!((status, body), (200, serde_json::json!("hello")));
}

#[test]
fn both_servers_delete_old_traces_while_recording_is_off_or_in_a_named_file() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    std::fs::write(dir.join("main.cor"), PROGRAM).unwrap();
    std::fs::create_dir(dir.join("state")).unwrap();
    let kept = dir.join("kept");
    let named = dir.join("named.jsonl");
    // Built before anything is asked, so a server starts at once.
    drop(serve_support::built_server(dir));

    let mut wrong = Vec::new();
    for server in ["corvid serve", "the built server"] {
        for asked in [("CORVID_TRACE_DISABLE", "1"), ("CORVID_TRACE_PATH", named.to_str().unwrap())] {
            let command = || {
                if server == "corvid serve" {
                    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
                    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
                    command
                } else {
                    let mut command = Command::new(dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" }));
                    command.env("CORVID_PORT", "0").current_dir(dir);
                    command
                }
            };
            let _ = std::fs::remove_dir_all(&kept);
            ask_once(command(), dir, asked);
            if kept.exists() {
                wrong.push(format!("{server}, {}: a folder was made", asked.0));
            }

            corvid_runtime::private_dir::make(&kept, "traces").unwrap();
            let (old, recent) = (kept.join("run-old.jsonl"), kept.join("run-recent.jsonl"));
            let two_days_ago = SystemTime::now() - Duration::from_secs(48 * 60 * 60);
            std::fs::File::create(&old).unwrap().set_modified(two_days_ago).unwrap();
            std::fs::write(&recent, "{}\n").unwrap();
            ask_once(command(), dir, asked);
            if old.exists() || !recent.exists() {
                wrong.push(format!("{server}, {}: the trace past `keep:` is there: {}, the recent one: {}", asked.0, old.exists(), recent.exists()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
