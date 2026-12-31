//! A retry given its kept answer names a run in `Corvid-Run` alike on both
//! servers (`docs/proposals/built-servers-answer-retries-once.md`). The
//! retry is a request of its own, so it is a run of its own; the header
//! names that run, the retry's, on `corvid serve` and on a built server.

mod serve_support;

use serde_json::json;
use std::path::Path;
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action move_card(card: Int, to: String) -> String requires permission("board.edit"):
    return "moved " + card.to_string() + " to " + to

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server app:
    retries answered for: 24 hours
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path, traces: &Path) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_TEST_TRACE_DIR", traces)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

/// The runs each of two calls with one key names, and whether each was a
/// replay.
fn the_runs(port: u16, ana: &[(String, String)]) -> Vec<(Vec<String>, bool)> {
    let keyed = serve_support::with(ana, ("Idempotency-Key", "move-3"));
    (0..2)
        .map(|_| {
            let (status, headers, _) = serve_support::request(port, "POST", "/actions/move_card", &json!({"card": 3, "to": "Done"}).to_string(), &keyed).expect("the server answers");
            assert_eq!(status, 200);
            let runs = headers.iter().filter(|(header, _)| header == "corvid-run").map(|(_, value)| value.clone()).collect();
            (runs, headers.iter().any(|(header, value)| header == "idempotent-replayed" && value == "true"))
        })
        .collect()
}

#[test]
fn a_replay_names_its_run_alike_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let mut answers = Vec::new();
    for built in [false, true] {
        let (data, traces) = (dir.path().join(format!("state-{built}")), dir.path().join(format!("traces-{built}")));
        std::fs::create_dir_all(&data).unwrap();
        let ana = serve_support::seed_actor(&data, "ana", "editor");
        let mut command = if built {
            serve_support::built_server(dir.path())
        } else {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
            command
        };
        let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &data, &traces));
        let server = Running(child, port);
        answers.push(the_runs(server.1, &ana));
        drop(server);
    }
    for (server, runs) in ["corvid serve", "the built server"].iter().zip(&answers) {
        let [(first, false), (retry, true)] = runs.as_slice() else { panic!("{server} answers the call, then replays it: {runs:?}") };
        assert!(first.len() == 1 && retry.len() == 1, "{server} names one run on each answer: {runs:?}");
        assert_ne!(first, retry, "{server} names the retry's own run, not the first call's: {runs:?}");
    }
}
