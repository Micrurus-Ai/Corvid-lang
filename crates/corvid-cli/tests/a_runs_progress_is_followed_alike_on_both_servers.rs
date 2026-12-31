//! A run's live progress followed alike on both servers
//! (`docs/proposals/run-receipts-on-a-built-server.md`, slice 2). A caller
//! that started a run with `Prefer: respond-async` follows it at
//! `/runs/<run>/progress`. They see one of the run's two branches finish
//! while the other waits, then the final snapshot, after which the stream
//! closes. A status read carries the same groups, a reconnect reads the
//! outcome at once, and anyone else is told there is no such run.
//!
//! The same program runs under `corvid serve` and as a built server, each
//! with its own data directory. Both servers' prompts reach one fake
//! OpenAI-compatible server, which holds the prompt that mentions "held"
//! until the test releases it. The answers compare alike, the run's ID
//! aside, which is new each time.

mod serve_support;

use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use serve_support::{request, with, Progress};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::Arc;

const PROGRAM: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

prompt answer(q: String) -> String:
    "Answer {q}."

action summarize() -> String requires permission("board.edit"):
    parallel:
        a = answer("held")
        b = answer("quick")
    return a + " " + b

traces: none
"#;

#[derive(Default)]
struct Provider {
    release: tokio::sync::Notify,
}

async fn chat(State(provider): State<Arc<Provider>>, Json(request): Json<Value>) -> Json<Value> {
    if request["messages"].to_string().contains("held") {
        provider.release.notified().await;
    }
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "ok"}}]}))
}

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings<'a>(command: &'a mut Command, data: &Path, model: &str) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_MODEL", model)
        .env_remove("CORVID_TEST_MOCK_LLM")
}

/// Everything one server answered, in order, with the run's ID put as
/// `<run>` so two servers' answers compare.
#[derive(Debug, PartialEq)]
struct Followed {
    /// The snapshot in which one branch of two had finished.
    midway: Value,
    /// A status read while the held branch waits.
    status_while_held: Value,
    /// The last snapshot, and whether the stream closed after it.
    last: Value,
    closed_after_last: bool,
    /// The IDs of the events seen, which only increase.
    ids_increase: bool,
    /// A status read once the run ended.
    status_at_end: Value,
    /// What a reconnect reads first, and whether it closed then.
    reconnect: Value,
    reconnect_closed: bool,
    /// Another person following the run.
    other_person: (u16, Value),
}

/// Start `summarize` on the server at `port` as `ana`, follow it, release
/// its held prompt midway, and say what was seen.
fn follow(port: u16, provider: &Provider, ana: &[(String, String)], bo: &[(String, String)]) -> Followed {
    let (status, _, receipt) = request(port, "POST", "/actions/summarize", "{}", &with(ana, ("Prefer", "respond-async"))).expect("the POST answers");
    assert_eq!(status, 202, "{receipt}");
    let run = receipt["run"].as_str().expect("a run").to_string();
    let unnamed = |value: Value| -> Value { serde_json::from_str(&value.to_string().replace(&run, "<run>")).unwrap() };
    let progress = receipt["progress"].as_str().unwrap().to_string();

    let (status, mut feed) = Progress::open(port, &progress, ana);
    assert_eq!(status, 200);
    let mut ids = Vec::new();
    let midway = loop {
        let (id, snapshot) = feed.next().expect("the stream reaches one branch of two finished");
        ids.push(id);
        if snapshot["groups"][0]["completed"] == 1 {
            break snapshot;
        }
    };
    let (_, _, status_while_held) = request(port, "GET", &format!("/runs/{run}"), "", ana).expect("the read answers");
    provider.release.notify_one();
    let last = loop {
        let (id, snapshot) = feed.next().expect("the stream reaches the final snapshot");
        ids.push(id);
        if snapshot["state"] != "running" {
            break snapshot;
        }
    };
    let closed_after_last = feed.next().is_none();
    let (_, _, status_at_end) = request(port, "GET", &format!("/runs/{run}"), "", ana).expect("the read answers");
    let (_, mut again) = Progress::open(port, &progress, ana);
    let reconnect = again.next().expect("the current snapshot comes first").1;
    let reconnect_closed = again.next().is_none();
    let (other_status, _, other_body) = request(port, "GET", &progress, "", bo).expect("the read answers");
    Followed {
        midway: unnamed(midway),
        status_while_held: unnamed(status_while_held),
        last: unnamed(last),
        closed_after_last,
        ids_increase: ids.windows(2).all(|pair| pair[0] < pair[1]),
        status_at_end: unnamed(status_at_end),
        reconnect: unnamed(reconnect),
        reconnect_closed,
        other_person: (other_status, other_body),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_runs_progress_is_followed_alike_on_both_servers() {
    let provider = Arc::new(Provider::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(provider.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let people = |data: &Path| {
        std::fs::create_dir_all(data).unwrap();
        (serve_support::seed_actor(data, "ana", "editor"), serve_support::seed_actor(data, "bo", "editor"))
    };

    let served_data = dir.path().join("served");
    let (ana, bo) = people(&served_data);
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &served_data, &model));
    let served = Running(child, port);
    let followed = provider.clone();
    let from_serve = tokio::task::spawn_blocking(move || follow(served.1, &followed, &ana, &bo)).await.unwrap();

    let built_data = dir.path().join("built");
    let (ana, bo) = people(&built_data);
    let (path, data, model) = (dir.path().to_path_buf(), built_data.clone(), model.clone());
    let followed = provider.clone();
    let from_built = tokio::task::spawn_blocking(move || {
        let mut command = serve_support::built_server(&path);
        let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &data, &model));
        let server = Running(child, port);
        follow(server.1, &followed, &ana, &bo)
    })
    .await
    .unwrap();

    let group = &from_serve.midway["groups"][0];
    assert_eq!((group["total"].as_u64(), group["completed"].as_u64(), group["running"].as_u64()), (Some(2), Some(1), Some(1)), "{from_serve:?}");
    assert_eq!(from_serve.last["state"], "succeeded", "{from_serve:?}");
    assert_eq!(from_serve.status_at_end["result"], json!({"status": 200, "body": "ok ok"}), "{from_serve:?}");
    assert!(from_serve.closed_after_last && from_serve.reconnect_closed && from_serve.ids_increase, "{from_serve:?}");
    assert_eq!(from_serve.other_person.0, 404, "{from_serve:?}");
    assert_eq!(from_serve, from_built, "corvid serve followed the run as on the left, the built server as on the right");
}
