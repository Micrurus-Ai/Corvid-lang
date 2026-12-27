//! A run receipt given alike on both servers
//! (`docs/proposals/run-receipts-on-a-built-server.md`, slice 1). A call to
//! an action with `Prefer: respond-async` is answered `202` with a receipt
//! naming its run; the person who started it reads the run at
//! `/runs/<run>` until it ends with the result its ordinary reply would
//! have carried; anyone else is told there is no such run; and an action
//! that runs without a sign-in gives no receipt.
//!
//! The same program runs under `corvid serve` and as a built server, each
//! with its own data directory, and the same calls are answered alike, the
//! run's ID aside, which is new each time.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action move_card(card: Int, to: String) -> String requires permission("board.edit"):
    return "moved " + card.to_string() + " to " + to

action spend(amount: Int) -> Result<Int, String> requires authenticated:
    if amount > 10:
        return Err("over budget")
    return Ok(amount)

action ping() -> String requires anyone:
    return "pong"

action count(from: Int) -> Stream<Int> requires authenticated:
    yield from
    yield from + 1

action count_down(from: Int) -> Stream<Int> requires authenticated:
    yield from
    yield 10 / (from - from)

traces: none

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

fn settings<'a>(command: &'a mut Command, data: &Path) -> &'a mut Command {
    command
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

/// An answer with the run's ID put as `<run>`, wherever it appears, so two
/// servers' answers compare.
#[derive(Debug, Clone, PartialEq)]
struct Answered {
    status: u16,
    location: Option<String>,
    cache_control: Option<String>,
    body: Value,
}

fn answered(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)], run: Option<&str>) -> Answered {
    let (status, headers, body) = serve_support::request(port, method, path, body, headers).expect("the server answers");
    let header = |name: &str| headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    // The ID the answer names, or the one asked about.
    let run = body["run"].as_str().map(str::to_string).or(run.map(str::to_string));
    let unnamed = |text: String| match &run {
        Some(run) => text.replace(run.as_str(), "<run>"),
        None => text,
    };
    Answered {
        status,
        location: header("location").map(unnamed),
        cache_control: header("cache-control"),
        body: serde_json::from_str(&unnamed(body.to_string())).unwrap(),
    }
}

/// Call `action` asking for a receipt; the run's ID, when one was given,
/// and the answer with it put as `<run>`.
fn call(port: u16, action: &str, input: Value, headers: &[(String, String)]) -> (Option<String>, Answered) {
    let asked = serve_support::with(headers, ("Prefer", "respond-async"));
    let (status, given, body) = serve_support::request(port, "POST", &format!("/actions/{action}"), &input.to_string(), &asked).expect("the server answers");
    let run = body["run"].as_str().map(str::to_string);
    let header = |name: &str| given.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    let unnamed = |text: String| match &run {
        Some(run) => text.replace(run.as_str(), "<run>"),
        None => text,
    };
    let answer = Answered {
        status,
        location: header("location").map(unnamed),
        cache_control: header("cache-control"),
        body: serde_json::from_str(&unnamed(body.to_string())).unwrap(),
    };
    (run, answer)
}

/// Read run `run` as `person` until it ends.
fn ended(port: u16, run: &str, person: &[(String, String)]) -> Answered {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let read = answered(port, "GET", &format!("/runs/{run}"), "", person, Some(run));
        if read.body["state"] != "running" || Instant::now() > deadline {
            return read;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What one server answered to the calls both are held to, in order.
fn the_calls(port: u16, ana: &[(String, String)], bo: &[(String, String)]) -> Vec<(String, Answered)> {
    let mut seen = Vec::new();
    let (moved, receipt) = call(port, "move_card", json!({"card": 3, "to": "Done"}), ana);
    seen.push(("a receipt".to_string(), receipt));
    let moved = moved.expect("a run");
    seen.push(("the run, read to its end".to_string(), ended(port, &moved, ana)));
    seen.push(("another person's read".to_string(), answered(port, "GET", &format!("/runs/{moved}"), "", bo, Some(&moved))));
    seen.push(("a read with no sign-in".to_string(), answered(port, "GET", &format!("/runs/{moved}"), "", &[], Some(&moved))));
    seen.push(("a run no one started".to_string(), answered(port, "GET", "/runs/rnothing", "", ana, None)));
    let (spent, _) = call(port, "spend", json!({"amount": 50}), ana);
    let spent = spent.expect("a run");
    seen.push(("a run that returned its declared error".to_string(), ended(port, &spent, ana)));
    seen.push(("an action anyone may call, signed in".to_string(), call(port, "ping", json!({}), ana).1));
    seen.push(("an action anyone may call, signed out".to_string(), call(port, "ping", json!({}), &[]).1));
    // A streamed action's run ends with its stream: completed, and failed
    // after its first item, keeping what was sent.
    let (counted, _) = call(port, "count", json!({"from": 1}), ana);
    seen.push(("a stream that completed, read to its end".to_string(), ended(port, &counted.expect("a run"), ana)));
    let (failed, _) = call(port, "count_down", json!({"from": 1}), ana);
    seen.push(("a stream that failed, read to its end".to_string(), ended(port, &failed.expect("a run"), ana)));
    // A call with a key gets its receipt once: a retry with the same key
    // and input is given the same receipt again, marked as replayed, and
    // starts no second run.
    let keyed = serve_support::with(ana, ("Idempotency-Key", "k1"));
    let (first, receipt) = call(port, "move_card", json!({"card": 4, "to": "Done"}), &keyed);
    seen.push(("a receipt for a call with a key".to_string(), receipt));
    let (again, receipt) = call(port, "move_card", json!({"card": 4, "to": "Done"}), &keyed);
    assert_eq!(again, first, "a retry is given the first call's run");
    seen.push(("the same call retried with its key".to_string(), receipt));
    let replayed = serve_support::request(port, "POST", "/actions/move_card", &json!({"card": 4, "to": "Done"}).to_string(), &serve_support::with(&keyed, ("Prefer", "respond-async"))).expect("the server answers").1;
    let marked = replayed.iter().find(|(name, _)| name == "idempotent-replayed").map(|(_, value)| value.clone());
    seen.push(("a retry is marked as replayed".to_string(), Answered { status: 0, location: marked, cache_control: None, body: Value::Null }));
    seen.push(("a stream's call with a key".to_string(), call(port, "count", json!({"from": 1}), &serve_support::with(ana, ("Idempotency-Key", "k2"))).1));
    seen
}

#[test]
fn a_run_receipt_is_given_alike_on_both_servers() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let people = |data: &Path| {
        std::fs::create_dir_all(data).unwrap();
        (serve_support::seed_actor(data, "ana", "editor"), serve_support::seed_actor(data, "bo", "editor"))
    };
    let served_data = dir.path().join("served");
    let (served_ana, bo) = people(&served_data);
    let served = serve(dir.path(), &served_data);
    let from_serve = the_calls(served.1, &served_ana, &bo);
    let built_data = dir.path().join("built");
    let (ana, bo) = people(&built_data);
    let server = built(dir.path(), &built_data);
    let from_built = the_calls(server.1, &ana, &bo);

    let receipt = &from_serve[0].1;
    assert_eq!(receipt.status, 202, "{receipt:?}");
    assert_eq!(receipt.body, json!({"kind": "action_run", "run": "<run>", "progress": "/runs/<run>/progress"}), "{receipt:?}");
    assert_eq!(from_serve[1].1.body["result"], json!({"status": 200, "body": "moved 3 to Done"}), "{:?}", from_serve[1]);
    let returned = &from_serve[5];
    assert_eq!(returned.0, "a run that returned its declared error");
    assert_eq!(returned.1.body["state"], "returned", "a declared error the action returned is not a failure: {returned:?}");
    let completed = &from_serve.iter().find(|(what, _)| what.starts_with("a stream that completed")).unwrap().1;
    assert_eq!(completed.body["state"], "succeeded", "{completed:?}");
    assert_eq!(completed.body["result"], json!({"status": 200, "body": {"items": [1, 2], "items_sent": 2, "ended": "completed"}}), "{completed:?}");
    let keyed = &from_serve.iter().find(|(what, _)| what == "a receipt for a call with a key").unwrap().1;
    assert_eq!(keyed.status, 202, "{keyed:?}");
    let marked = &from_serve.iter().find(|(what, _)| what == "a retry is marked as replayed").unwrap().1;
    assert_eq!(marked.location.as_deref(), Some("true"), "{marked:?}");
    let failed = &from_serve.iter().find(|(what, _)| what.starts_with("a stream that failed")).unwrap().1;
    assert_eq!((&failed.body["state"], &failed.body["result"]["body"]["items"]), (&json!("failed"), &json!([1])), "{failed:?}");

    for ((what, served), (_, built)) in from_serve.iter().zip(&from_built) {
        // A signed-in caller's refusal is kept by no cache on a built server
        // (`answer_headers`). `corvid serve` sends the same once its half of
        // the shared header rule is built; until then these rows hold that
        // one header on the built server alone. Empty this list then.
        if SERVE_DOES_NOT_MARK_PRIVATE_YET.contains(&what.as_str()) && served.cache_control.is_none() {
            assert_eq!(built.cache_control.as_deref(), Some(corvid_runtime::answer_headers::PRIVATE), "{what}: {built:?}");
            let built = Answered { cache_control: None, ..built.clone() };
            assert_eq!(served, &built, "{what}: corvid serve answered {served:?}, the built server {built:?}");
            continue;
        }
        assert_eq!(served, built, "{what}: corvid serve answered {served:?}, the built server {built:?}");
    }
}

/// Answers `corvid serve` does not yet mark private for a signed-in
/// caller, where a built server does.
const SERVE_DOES_NOT_MARK_PRIVATE_YET: [&str; 1] = ["a stream's call with a key"];
