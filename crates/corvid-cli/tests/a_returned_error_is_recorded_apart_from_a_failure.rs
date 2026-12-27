//! A declared error an action chose to return is recorded `returned`, apart
//! from a run that did not answer, which stays `failed`, and a success stays
//! `succeeded` (docs/proposals/a-returned-error-is-not-a-failure.md). The
//! same program, person and calls, against `corvid serve` and a built
//! server, give the same entries in the person's activity: both servers
//! end a call that answered through the one rule, `Execution::answered`.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const APP: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

type Missing:
    card: Int

action look(card: Int) -> Result<String, Missing> requires permission("board.edit"):
    if card == 0:
        return Err(Missing(card))
    return Ok("card " + card.to_string())

action share(among: Int) -> Int requires permission("board.edit"):
    return 10 / among

traces: none
"#;

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
        .stderr(Stdio::null())
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
}

fn serve(dir: &Path, data: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

fn built(dir: &Path, data: &Path) -> Running {
    let mut command = serve_support::built_server(dir);
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, data));
    Running(child, port)
}

/// The answers to a success, a returned error and a fault, then what the
/// person's activity says of each, oldest first, without ids and times.
fn the_calls(port: u16, data: &Path) -> (Vec<u16>, Vec<Value>) {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let send = |path: &str, body: Value| serve_support::request(port, "POST", path, &body.to_string(), &ana).expect("the server answers").0;
    let statuses = vec![send("/actions/look", json!({"card": 3})), send("/actions/look", json!({"card": 0})), send("/actions/share", json!({"among": 0}))];
    let (status, _, history) = serve_support::request(port, "GET", "/__activity", "", &ana).expect("the server answers");
    assert_eq!(status, 200, "{history}");
    let mut entries: Vec<Value> = history["activity"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| {
            let mut execution = entry["execution"].clone();
            execution.as_object_mut().expect("an execution").remove("at_ms");
            json!({ "action": entry["action"], "inputs": entry["inputs"], "execution": execution })
        })
        .collect();
    entries.reverse();
    (statuses, entries)
}

#[test]
fn a_returned_error_is_recorded_apart_from_a_failure_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let (serve_data, built_data) = (dir.path().join("serve-state"), dir.path().join("built-state"));
    let (statuses, served) = {
        let server = serve(dir.path(), &serve_data);
        the_calls(server.1, &serve_data)
    };

    assert_eq!(statuses, [200, 422, 500], "{served:#?}");
    assert_eq!(served.len(), 3, "{served:#?}");
    // A success keeps the form it was recorded in before `returned` came:
    // the whole answer, a `Result`'s `Ok` with its tag, as the reply
    // encodes it.
    assert_eq!(served[0]["execution"], json!({"status": "succeeded", "result": {"tag": "ok", "ok": "card 3"}}), "a success is unchanged: {served:#?}");
    assert_eq!(
        served[1]["execution"],
        json!({"status": "returned", "error": {"card": 0}}),
        "the declared error the action returned is an answer, apart from a failure: {served:#?}"
    );
    assert_eq!(served[2]["execution"]["status"], "failed", "a fault is still a failure: {served:#?}");
    assert!(served[2]["execution"]["error"]["public"].is_string(), "a failure carries the sentence its caller was given: {served:#?}");

    let (built_statuses, built_entries) = {
        let server = built(dir.path(), &built_data);
        the_calls(server.1, &built_data)
    };
    assert_eq!(built_statuses, statuses, "the built server answered {built_statuses:?}");
    assert_eq!(served, built_entries, "`corvid serve` recorded {served:#?}, the built server {built_entries:#?}");
}
