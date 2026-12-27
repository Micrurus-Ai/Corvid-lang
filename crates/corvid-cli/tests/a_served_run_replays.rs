//! A request `corvid serve` recorded replays to the same answer, whatever
//! its handler takes. An action's caller (`by: Caller`) and a route's path
//! record are written to the trace as objects, and replay refused both with
//! "expected `route path params`, got `object`". A choice and an `Option`
//! are written in their public form (the choice's name, the value or
//! `null`), which replay did not read either.

mod serve_support;

use serde_json::{json, Value};
use serve_support::{request, seed_actor_with, CSRF_SECRET};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

choice Column:
    Planned
    Done

action sign(note: String, by: Caller) -> String requires authenticated:
    return note + " signed by " + by.tenant + "/" + by.id

action file(card: Int, to: Column, note: Option<String>) -> String requires anyone:
    shown = match note:
        Some(text) -> text
        None -> "no note"
    return card.to_string() + " filed: " + shown

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server board:
    route GET "/cards/{card: Int}" -> json String:
        return "card " + path.card.to_string()
"#;

struct ServedApp {
    child: Child,
    port: u16,
    traces: PathBuf,
    /// The headers a request from the signed-in editor carries.
    editor: Vec<(String, String)>,
    dir: tempfile::TempDir,
}

impl Drop for ServedApp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn corvid() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

fn serve() -> ServedApp {
    let dir = tempfile::tempdir().unwrap();
    let traces = dir.path().join("runs");
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor_with(&data, "editor-1", Some("editor"));
    let src = dir.path().join("main.cor");
    std::fs::write(&src, PROGRAM).unwrap();
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(corvid())
            .args(["serve", src.to_str().unwrap(), "--listen", "127.0.0.1:0"])
            .env("CORVID_TEST_TRACE_DIR", &traces)
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .current_dir(dir.path()),
    );
    ServedApp { child, port, traces, editor, dir }
}

/// Send one request; its answer and the trace of the run that answered it.
fn send(app: &ServedApp, method: &str, path: &str, body: &Value, headers: &[(String, String)]) -> (Value, PathBuf) {
    let body = if body.is_null() { String::new() } else { body.to_string() };
    let (status, names, answer) = request(app.port, method, path, &body, headers).expect("the request completes");
    assert_eq!(status, 200, "{answer}");
    let run = names.iter().find(|(name, _)| name == "corvid-run").map(|(_, run)| run.clone()).unwrap_or_else(|| panic!("no Corvid-Run header: {names:?}"));
    (answer, app.traces.join(format!("{run}.jsonl")))
}

/// Replay `trace` against the program; what it printed, or why it failed.
fn replay(dir: &Path, trace: &Path) -> Result<String, String> {
    let replayed = Command::new(corvid())
        .args(["replay", trace.to_str().unwrap(), "--source", "main.cor"])
        .current_dir(dir)
        .env_remove("CORVID_MODEL")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&replayed.stdout).into_owned();
    if replayed.status.success() { Ok(stdout) } else { Err(String::from_utf8_lossy(&replayed.stderr).into_owned()) }
}

#[test]
fn an_action_that_takes_its_caller_replays_to_the_same_answer() {
    let app = serve();
    let (answer, trace) = send(&app, "POST", "/actions/sign", &json!({"note": "Ship it"}), &app.editor);
    assert_eq!(answer, json!("Ship it signed by public/editor-1"));
    let replayed = replay(app.dir.path(), &trace).unwrap_or_else(|why| panic!("{why}"));
    assert!(replayed.contains("Ship it signed by public/editor-1"), "the same answer: {replayed}");
}

#[test]
fn an_action_given_a_choice_and_an_option_replays_to_the_same_answer() {
    let app = serve();
    for (body, expected) in [
        (json!({"card": 3, "to": "Done", "note": "soon"}), "3 filed: soon"),
        (json!({"card": 4, "to": "Planned"}), "4 filed: no note"),
    ] {
        let (answer, trace) = send(&app, "POST", "/actions/file", &body, &[]);
        assert_eq!(answer, json!(expected));
        let replayed = replay(app.dir.path(), &trace).unwrap_or_else(|why| panic!("{body}: {why}"));
        assert!(replayed.contains(expected), "the same answer: {replayed}");
    }
}

#[test]
fn a_route_that_reads_its_path_replays_to_the_same_answer() {
    let app = serve();
    let (answer, trace) = send(&app, "GET", "/cards/7", &Value::Null, &[]);
    assert_eq!(answer, json!("card 7"));
    let replayed = replay(app.dir.path(), &trace).unwrap_or_else(|why| panic!("{why}"));
    assert!(replayed.contains("card 7"), "the same answer: {replayed}");
}
