//! A route answered with media, or with a page that moves the browser on,
//! ends its run in the trace on both servers, as every other answer does:
//! one `RunCompleted`, with the handler's result, so the run can be read
//! and replayed. The built server once ended the process as it sent such an
//! answer, before the run's end was written, and left a trace with no end.

mod serve_support;

use corvid_trace_schema::{read_events_from_path, TraceEvent};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROGRAM: &str = r#"import "std:ui" as ui

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server app:
    route GET "/picture" -> image png:
        return match Bytes.from_base64("iVBORw0KGgo="):
            Ok(picture) -> picture
            Err(_) -> "".utf8()

    route GET "/not-audio" -> audio mp3:
        return "words, not sound".utf8()

    route GET "/lookout" -> html:
        return ui.redirect_page("en", "Lookout", "/search?term=owls")
"#;

const PATHS: [&str; 3] = ["/picture", "/not-audio", "/lookout"];

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The status of `GET path` and the run its answer names.
fn get(port: u16, path: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("an answer");
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let run = head.lines().find_map(|line| line.strip_prefix("corvid-run: ")).unwrap_or_else(|| panic!("{path}'s answer names its run:\n{head}"));
    (status, run.trim().to_string())
}

/// How the run `run` ended in the traces under `traces`: how many ends it
/// has, whether it succeeded, and its result.
fn end_of(traces: &Path, run: &str) -> (usize, bool, Option<Value>) {
    for _ in 0..100 {
        for file in std::fs::read_dir(traces).into_iter().flatten().flatten().map(|entry| entry.path()) {
            let Ok(events) = read_events_from_path(&file) else { continue };
            if !events.iter().any(|event| matches!(event, TraceEvent::RunStarted { run_id, .. } if run_id == run)) {
                continue;
            }
            let ends: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    TraceEvent::RunCompleted { run_id, ok, result, .. } if run_id == run => Some((*ok, result.clone())),
                    _ => None,
                })
                .collect();
            if let Some((ok, result)) = ends.first().cloned() {
                return (ends.len(), ok, result);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let found: Vec<String> = std::fs::read_dir(traces)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| format!("{}: {:?}", entry.path().display(), read_events_from_path(&entry.path()).map(|events| events.len())))
        .collect();
    panic!("the run `{run}` never ended in its trace; the traces: {found:#?}");
}

fn answers(mut command: Command, dir: &Path, traces: &str) -> Vec<(u16, usize, bool, Option<Value>)> {
    let traces = dir.join(traces);
    command.env("CORVID_TEST_TRACE_DIR", &traces).stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let running = Running(child);
    let ended = PATHS
        .iter()
        .map(|path| {
            let (status, run) = get(port, path);
            let (ends, ok, result) = end_of(&traces, &run);
            (status, ends, ok, result)
        })
        .collect();
    drop(running);
    ended
}

#[test]
fn a_media_answer_or_a_redirect_ends_its_run_alike_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let served = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir.path());
        command
    };
    let from_serve = answers(served, dir.path(), "serve-traces");
    let from_built = answers(serve_support::built_server(dir.path()), dir.path(), "built-traces");

    let statuses: Vec<u16> = from_serve.iter().map(|answer| answer.0).collect();
    assert_eq!(statuses, [200, 500, 303], "{from_serve:?}");
    for (path, (_, ends, ok, result)) in PATHS.iter().zip(&from_serve) {
        assert_eq!(*ends, 1, "{path}'s run ends once");
        assert!(*ok && result.is_some(), "{path}'s handler finished, so its run did: {result:?}");
    }
    assert_eq!(from_built, from_serve, "the built server ends each run as corvid serve does");
}
