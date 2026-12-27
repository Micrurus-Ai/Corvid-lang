//! A run started with `Prefer: respond-async` whose action returns one of
//! the errors it declares ends `returned` at `GET /runs/<run>`, apart from
//! a run that did not answer, which stays `failed`, and a success stays
//! `succeeded` (docs/proposals/a-returned-error-is-not-a-failure.md, "Narrowed,
//! and what comes next"). The run's state and the person's record of the
//! call say the same word.
//!
//! This holds `corvid serve`. A built server is held to the same answers by
//! `a_run_receipt_is_given_alike_on_both_servers`.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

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

fn serve(dir: &Path, data: &Path) -> Running {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(dir)
        .stderr(Stdio::null())
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    Running(child, port)
}

/// Start `action` as a run, and read it until it ends.
fn ended_run(port: u16, action: &str, input: Value, person: &[(String, String)]) -> Value {
    let asked = serve_support::with(person, ("Prefer", "respond-async"));
    let (status, _, receipt) = serve_support::request(port, "POST", &format!("/actions/{action}"), &input.to_string(), &asked).expect("the server answers");
    assert_eq!(status, 202, "{receipt}");
    let run = receipt["run"].as_str().expect("a run").to_string();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (status, _, read) = serve_support::request(port, "GET", &format!("/runs/{run}"), "", person).expect("the server answers");
        assert_eq!(status, 200, "{read}");
        if read["state"] != "running" {
            return read;
        }
        assert!(Instant::now() < deadline, "the run never ended: {read}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_run_that_returned_its_declared_error_ends_returned() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), APP).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let server = serve(dir.path(), &data);

    let success = ended_run(server.1, "look", json!({"card": 3}), &ana);
    assert_eq!(success["state"], "succeeded", "a success is unchanged: {success}");
    assert_eq!(success["result"], json!({"status": 200, "body": {"tag": "ok", "ok": "card 3"}}), "{success}");

    let returned = ended_run(server.1, "look", json!({"card": 0}), &ana);
    assert_eq!(returned["state"], "returned", "the action answered with the error it declares, which is not a failure: {returned}");
    assert_eq!(returned["result"]["status"], 422, "the result is the reply the call would have had: {returned}");
    assert_eq!(returned["result"]["body"]["err"], json!({"card": 0}), "{returned}");

    let fault = ended_run(server.1, "share", json!({"among": 0}), &ana);
    assert_eq!(fault["state"], "failed", "a run that did not answer is still a failure: {fault}");
    assert_eq!(fault["result"]["status"], 500, "{fault}");

    // The person's record of each call says the same word as its run.
    let (status, _, history) = serve_support::request(server.1, "GET", "/__activity", "", &ana).expect("the server answers");
    assert_eq!(status, 200, "{history}");
    let mut words: Vec<Value> = history["activity"].as_array().expect("a list").iter().map(|entry| entry["execution"]["status"].clone()).collect();
    words.reverse();
    assert_eq!(words, [json!("succeeded"), json!("returned"), json!("failed")], "{history}");
}
