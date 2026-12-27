//! A run cancelled alike on both servers
//! (`docs/proposals/run-receipts-on-a-built-server.md`, slice 3). A caller
//! that started a run with `Prefer: respond-async` cancels it at
//! `/runs/<run>/cancel` while its first model call waits. The run stops
//! before its next call, which is never made, and ends `cancelled` with the
//! result `corvid serve` gives. Cancelling again answers the final status,
//! anyone else is told there is no such run, and the person's record says
//! they stopped it.
//!
//! The same program runs under `corvid serve` and as a built server, each
//! with its own data directory. Both servers' prompts reach one fake
//! OpenAI-compatible server, which holds the prompt that mentions "held"
//! until the test releases it, and counts the prompts that mention "after".

mod serve_support;

use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use serve_support::{request, with};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    a = answer("held")
    b = answer("after")
    return a + " " + b

action tell() -> Stream<String> requires permission("board.edit"):
    yield answer("held")
    yield answer("after")
"#;

#[derive(Default)]
struct Provider {
    reached: tokio::sync::Notify,
    release: tokio::sync::Notify,
    after: AtomicUsize,
}

async fn chat(State(provider): State<Arc<Provider>>, Json(request): Json<Value>) -> Json<Value> {
    let said = request["messages"].to_string();
    if said.contains("held") {
        provider.reached.notify_one();
        provider.release.notified().await;
    }
    if said.contains("after") {
        provider.after.fetch_add(1, Ordering::SeqCst);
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

/// Everything one server answered, with the run's ID put as `<run>`.
#[derive(Debug, PartialEq)]
struct Cancelled {
    /// The cancel's answer while the run waits.
    cancel: (u16, Value),
    /// The status read once the run ended.
    ended: Value,
    /// How many prompts after the cancel were sent.
    prompts_after: usize,
    /// Cancelling the ended run.
    again: (u16, Value),
    /// Another person cancelling it.
    other_person: (u16, Value),
    /// The person's record of their calls.
    record: Value,
}

/// The person's record of their calls, without the times and ids each
/// server gives its own.
fn record(port: u16, person: &[(String, String)]) -> Value {
    let (_, _, mut feed) = request(port, "GET", "/__activity", "", person).expect("the server answers");
    for entry in feed["activity"].as_array_mut().into_iter().flatten() {
        let entry = entry.as_object_mut().unwrap();
        entry.remove("id");
        entry.remove("requested_ms");
        if let Some(execution) = entry.get_mut("execution").and_then(Value::as_object_mut) {
            execution.remove("at_ms");
        }
    }
    feed
}

/// Start `action` on the server at `port` as `ana`, cancel it while its
/// first prompt waits, release that prompt, and say what was seen.
fn cancel(port: u16, action: &str, provider: &Provider, runtime: &tokio::runtime::Handle, ana: &[(String, String)], bo: &[(String, String)]) -> Cancelled {
    provider.after.store(0, Ordering::SeqCst);
    let (status, _, receipt) = request(port, "POST", &format!("/actions/{action}"), "{}", &with(ana, ("Prefer", "respond-async"))).expect("the POST answers");
    assert_eq!(status, 202, "{receipt}");
    let run = receipt["run"].as_str().expect("a run").to_string();
    let unnamed = |value: Value| -> Value { serde_json::from_str(&value.to_string().replace(&run, "<run>")).unwrap() };
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(60), provider.reached.notified()).await.expect("the first prompt is sent");
    });
    let path = format!("/runs/{run}/cancel");
    let (cancel_status, _, cancel_body) = request(port, "POST", &path, "", ana).expect("the cancel answers");
    provider.release.notify_one();
    let deadline = Instant::now() + Duration::from_secs(60);
    let ended = loop {
        let (_, _, read) = request(port, "GET", &format!("/runs/{run}"), "", ana).expect("the read answers");
        if read["state"] != "running" {
            break read;
        }
        assert!(Instant::now() < deadline, "the run did not end: {read}");
        std::thread::sleep(Duration::from_millis(50));
    };
    let (again_status, _, again_body) = request(port, "POST", &path, "", ana).expect("the cancel answers");
    let (other_status, _, other_body) = request(port, "POST", &path, "", bo).expect("the cancel answers");
    Cancelled {
        cancel: (cancel_status, unnamed(cancel_body)),
        ended: unnamed(ended),
        prompts_after: provider.after.load(Ordering::SeqCst),
        again: (again_status, unnamed(again_body)),
        other_person: (other_status, other_body),
        record: record(port, ana),
    }
}

/// The actions each server's run is cancelled in: one that answers, and
/// one that answers a stream.
const ACTIONS: [&str; 2] = ["summarize", "tell"];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_is_cancelled_alike_on_both_servers() {
    let provider = Arc::new(Provider::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(provider.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });
    let runtime = tokio::runtime::Handle::current();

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
    let (followed, handle) = (provider.clone(), runtime.clone());
    let from_serve = tokio::task::spawn_blocking(move || ACTIONS.map(|action| cancel(served.1, action, &followed, &handle, &ana, &bo))).await.unwrap();

    let built_data = dir.path().join("built");
    let (ana, bo) = people(&built_data);
    let (path, data, model) = (dir.path().to_path_buf(), built_data.clone(), model.clone());
    let (followed, handle) = (provider.clone(), runtime.clone());
    let from_built = tokio::task::spawn_blocking(move || {
        let mut command = serve_support::built_server(&path);
        let (child, port) = serve_support::serve_on_its_own_port(settings(&mut command, &data, &model));
        let server = Running(child, port);
        ACTIONS.map(|action| cancel(server.1, action, &followed, &handle, &ana, &bo))
    })
    .await
    .unwrap();

    let [from_serve, streamed_from_serve] = from_serve;
    let [from_built, streamed_from_built] = from_built;
    // A streamed run stops at its next call as any run does, and ends
    // cancelled with the same result, its record keeping the item sent.
    assert_eq!(streamed_from_serve.ended["state"], "cancelled", "{streamed_from_serve:?}");
    assert_eq!(streamed_from_serve.ended["result"], from_serve.ended["result"], "{streamed_from_serve:?}");
    assert_eq!(streamed_from_serve.prompts_after, 0, "{streamed_from_serve:?}");
    assert_eq!(streamed_from_serve, streamed_from_built, "corvid serve cancelled the streamed run as on the left, the built server as on the right");
    assert_eq!(from_serve.cancel.0, 202, "{from_serve:?}");
    assert_eq!(from_serve.cancel.1["state"], "running", "{from_serve:?}");
    assert_eq!(from_serve.ended["state"], "cancelled", "{from_serve:?}");
    assert_eq!(
        from_serve.ended["result"],
        json!({"status": 499, "body": {"error": "cancelled", "detail": "the person who started this run cancelled it"}}),
        "{from_serve:?}"
    );
    assert_eq!(from_serve.prompts_after, 0, "the call after the cancel is never made: {from_serve:?}");
    assert_eq!(from_serve.again.0, 200, "{from_serve:?}");
    assert_eq!(from_serve.again.1, from_serve.ended, "{from_serve:?}");
    assert_eq!(from_serve.other_person.0, 404, "{from_serve:?}");
    assert_eq!(from_serve, from_built, "corvid serve cancelled the run as on the left, the built server as on the right");
}
