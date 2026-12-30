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

/// It asks a model, so a built program of it opens a trace: one that calls
/// nothing has nothing to record.
const REPLAYED: &str = r#"traces:
    location: "kept"
    keep: 24 hours

prompt words() -> String:
    "Greet."

@replayable
agent main() -> String:
    return words()
"#;

/// A built program that replays a trace deletes none: the one it replays
/// may be past `keep:` and in the folder the program declares, whether the
/// replay records there too, in a file of its own, or nowhere.
#[test]
fn a_replay_deletes_no_trace() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    std::fs::write(dir.join("main.cor"), REPLAYED).unwrap();
    let built = corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid")).arg("main.cor").current_dir(dir).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let run = |settings: &[(&str, &Path)]| {
        let mut command = Command::new(dir.join("target").join("bin").join(format!("main{}", std::env::consts::EXE_SUFFIX)));
        command.current_dir(dir).env("CORVID_TEST_MOCK_LLM", "1").env("CORVID_TEST_MOCK_LLM_RESPONSE", "hello").env("CORVID_MODEL", "mock-1");
        for name in ["CORVID_TRACE_DISABLE", "CORVID_TRACE_PATH", "CORVID_REPLAY_TRACE_PATH"] {
            command.env_remove(name);
        }
        let output = command.envs(settings.iter().copied()).output().unwrap();
        assert!(output.status.success(), "{settings:?}: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "hello", "{settings:?}");
    };
    let recorded = dir.join("recorded.jsonl");
    run(&[("CORVID_TRACE_PATH", &recorded)]);

    let kept = dir.join("kept");
    corvid_runtime::private_dir::make(&kept, "traces").unwrap();
    let old = kept.join("run-old.jsonl");
    let put_an_old_one = || {
        std::fs::copy(&recorded, &old).unwrap();
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(48 * 60 * 60)).unwrap();
    };
    let elsewhere = dir.join("elsewhere.jsonl");
    for more in [&[][..], &[("CORVID_TRACE_PATH", elsewhere.as_path())], &[("CORVID_TRACE_DISABLE", Path::new("1"))]] {
        put_an_old_one();
        let mut settings = vec![("CORVID_REPLAY_TRACE_PATH", old.as_path())];
        settings.extend(more);
        run(&settings);
        assert!(old.exists(), "the trace it replayed is still there: {more:?}");
        // The same run without a replay clears it, so there was something
        // to keep: once an hour, by the marker, which is taken away here.
        let _ = std::fs::remove_file(kept.join(".corvid-swept"));
        run(more);
        assert!(!old.exists(), "a run that replays nothing clears it: {more:?}");
        let _ = std::fs::remove_file(kept.join(".corvid-swept"));
    }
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
