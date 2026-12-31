//! A person's record of a call says `pending` only while something can
//! still end it (`docs/proposals/a-request-that-never-answered-is-recorded.md`).
//! On `corvid serve` and on a built server alike: a server killed
//! mid-request leaves a record the next start ends as stopped, and a caller
//! that leaves a plain action stops it, and its record says so. Through a
//! real `corvid serve`: a call another live server is running is left
//! alone. The drain deadline's half is in
//! `a_stopped_server_finishes_its_requests`.
#![cfg(unix)]

mod serve_support;

use axum::{routing::post, Json, Router};
use corvid_runtime::activity::{ActivityRequest, ActivityStore, RequestedBy, CALLER_LEFT_UNANSWERED, SERVER_STOPPED};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"traces: none

identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

prompt think(question: String) -> String:
    """
    Think about {question}
    """

action ponder() -> String requires authenticated:
    return think("everything")
"#;

/// A model the test holds: it says when it was asked, and answers only
/// once the test lets it, so nothing here depends on how long a step takes.
struct Model {
    asked: tokio::sync::Notify,
    answer: tokio::sync::watch::Sender<bool>,
}

async fn chat(axum::extract::State(model): axum::extract::State<Arc<Model>>) -> Json<Value> {
    model.asked.notify_one();
    let mut may_answer = model.answer.subscribe();
    let _ = tokio::time::timeout(Duration::from_secs(300), may_answer.wait_for(|answer| *answer)).await;
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "Done."}}]}))
}

/// The held model, and the setting that names it.
async fn held_model() -> (Arc<Model>, String) {
    let model = Arc::new(Model { asked: tokio::sync::Notify::new(), answer: tokio::sync::watch::channel(false).0 });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let named = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(model.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });
    (model, named)
}

/// Which server runs the program.
#[derive(Clone, Copy, Debug)]
enum Server {
    Serve,
    Built,
}

/// Start `corvid serve` on the program in `root`, keeping its records in
/// `data`.
fn serve(root: &Path, data: &Path, model: &str) -> (Child, u16) {
    start(Server::Serve, root, data, model)
}

/// Start `server` on the program in `root`, keeping its records in `data`.
/// A built server is built by the caller first ([`serve_support::built_server`]).
fn start(server: Server, root: &Path, data: &Path, model: &str) -> (Child, u16) {
    let mut command = match server {
        Server::Serve => {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]);
            command
        }
        Server::Built => {
            let mut command = Command::new(root.join("target").join("server").join("main_server"));
            command.env("CORVID_PORT", "0");
            command
        }
    };
    command
        .current_dir(root)
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        // A server with a provider's credentials needs its public address.
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_MODEL", model)
        .env("OPENAI_COMPAT_API_KEY", "local")
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_SERVE_STATE")
        .stdin(Stdio::null());
    serve_support::serve_on_its_own_port(&mut command)
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// What the person's record says of each of their calls, oldest first,
/// as a server answers it at `/__activity`, without the times.
fn executions(port: u16, person: &[(String, String)]) -> Vec<Value> {
    let (status, _, feed) = serve_support::request(port, "GET", "/__activity", "", person).expect("the server answers");
    assert_eq!(status, 200, "{feed}");
    let mut executions: Vec<Value> = feed["activity"].as_array().expect("a list of calls").iter().map(|entry| entry["execution"].clone()).collect();
    for execution in &mut executions {
        execution.as_object_mut().unwrap().remove("at_ms");
    }
    executions.reverse();
    executions
}

/// [`executions`], once `ready` holds for them; they are read again until
/// it does, for as long as a loaded machine may take.
async fn executions_once(port: u16, person: &[(String, String)], ready: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let person = person.to_vec();
        let read = tokio::task::spawn_blocking(move || executions(port, &person)).await.unwrap();
        if ready(&read) || Instant::now() > deadline {
            return read;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn pending() -> Value {
    json!({"status": "pending"})
}

fn stopped_by_the_server() -> Value {
    json!({"status": "failed", "error": {"public": SERVER_STOPPED}})
}

async fn asked(model: &Model) {
    tokio::time::timeout(Duration::from_secs(60), model.asked.notified()).await.expect("the model is asked");
}

/// A server killed outright has no chance to end its records. The next
/// start ends them: the call that was running, and a pending call an
/// earlier release recorded, which names no start. Alike on both servers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_cut_off_by_a_killed_server_reads_as_stopped_once_a_server_starts() {
    let (model, named) = held_model().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let _ = serve_support::built_server(dir.path());
    for server in [Server::Serve, Server::Built] {
        let data = dir.path().join(format!("{server:?}"));
        std::fs::create_dir_all(&data).unwrap();
        let ana = serve_support::seed_actor(&data, "ana", "editor");

        let (mut child, port) = start(server, dir.path(), &data, &named);
        let person = ana.clone();
        let call = std::thread::spawn(move || serve_support::patient_post(port, "/actions/ponder", &person));
        asked(&model).await;
        assert_eq!(executions(port, &ana), [pending()], "{server:?}: the call is running");
        assert!(Command::new("kill").args(["-KILL", &child.id().to_string()]).status().unwrap().success());
        child.wait().unwrap();
        assert_eq!(tokio::task::spawn_blocking(move || call.join().unwrap()).await.unwrap(), None, "{server:?}: the call got no answer");

        // A pending call as an earlier release recorded it: no start named.
        ActivityStore::open(data.join("activity.sqlite"))
            .unwrap()
            .record(&ActivityRequest {
                tenant_id: "public".into(),
                actor_id: "ana".into(),
                action: "ponder".into(),
                requested_by: RequestedBy::Person,
                inputs: json!({}),
                requested_ms: 1,
            })
            .unwrap();

        let (again, port) = start(server, dir.path(), &data, &named);
        let read = executions(port, &ana);
        stop(again);
        assert_eq!(read, [stopped_by_the_server(), stopped_by_the_server()], "{server:?}");
    }
}

/// A caller that closes its connection to a plain action stops the call,
/// and its record says so at once, in a stream's own status. Alike on both
/// servers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_caller_that_leaves_a_plain_action_is_recorded_as_having_left() {
    let (model, named) = held_model().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let _ = serve_support::built_server(dir.path());
    for server in [Server::Serve, Server::Built] {
        let data = dir.path().join(format!("{server:?}"));
        std::fs::create_dir_all(&data).unwrap();
        let ana = serve_support::seed_actor(&data, "ana", "editor");

        let (child, port) = start(server, dir.path(), &data, &named);
        let connection = serve_support::open_post(port, "/actions/ponder", &ana).expect("the call is sent");
        asked(&model).await;
        assert_eq!(executions(port, &ana), [pending()], "{server:?}: the call is running");
        drop(connection);
        let read = executions_once(port, &ana, |read| read != [pending()]).await;
        stop(child);
        assert_eq!(read, [json!({"status": "cancelled", "reason": CALLER_LEFT_UNANSWERED})], "{server:?}");
    }
}

/// Two servers may share one data directory. A server that starts leaves a
/// call another live server is running as it is, and that call then ends
/// as it would have.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_another_live_server_is_running_is_left_alone() {
    let (model, named) = held_model().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");

    let (first, port) = serve(dir.path(), &data, &named);
    let person = ana.clone();
    let call = std::thread::spawn(move || serve_support::patient_post(port, "/actions/ponder", &person));
    asked(&model).await;

    let (second, second_port) = serve(dir.path(), &data, &named);
    let seen_by_the_second = executions(second_port, &ana);
    model.answer.send_replace(true);
    let answer = tokio::task::spawn_blocking(move || call.join().unwrap()).await.unwrap();
    let ended = executions_once(second_port, &ana, |read| read != [pending()]).await;
    stop(first);
    stop(second);
    assert_eq!(seen_by_the_second, [pending()], "the first server is alive and running it");
    assert_eq!(answer, Some((200, json!("Done."))));
    assert_eq!(ended, [json!({"status": "succeeded", "result": "Done."})]);
}
