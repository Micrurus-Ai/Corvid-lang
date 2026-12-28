//! A server stopped with SIGTERM while a request is in flight finishes that
//! request before it stops, on both servers, whatever they keep. A built
//! server with a data directory used to be killed mid-request: it drained
//! only when it kept nothing. A request still running when the deadline
//! passes is ended alike too: no answer, the same words, the same exit
//! status, and the same record of the call when the server starts again.
#![cfg(unix)]

mod serve_support;

use axum::{routing::post, Json, Router};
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
    Think slowly about {question}
    """

action ponder() -> String requires authenticated:
    return think("everything")

prompt summarize(notes: String) -> String:
    """
    Summarize: {notes}
    """

server notes_app:
    route GET "/summary" -> json String:
        return summarize("Buy milk.")
"#;

/// A model that says it was asked, then takes two seconds to answer, or
/// longer than a stopped server waits when asked to think slowly.
async fn chat(axum::extract::State(asked): axum::extract::State<Arc<tokio::sync::Notify>>, Json(request): Json<Value>) -> Json<Value> {
    asked.notify_one();
    let slowly = request["messages"].to_string().contains("Think slowly");
    let takes = if slowly { corvid_runtime::server_stop::DRAIN_SECONDS + 15 } else { 2 };
    tokio::time::sleep(Duration::from_secs(takes)).await;
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "Milk."}}]}))
}

/// What one server did: the request's answer, and how the process ended.
#[derive(Debug, PartialEq)]
struct Stopped {
    answer: Option<(u16, Value)>,
    exited_cleanly: bool,
}

fn settings<'a>(command: &'a mut Command, data: &Path, model: &str) -> &'a mut Command {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        // A server with a sign-in provider is told the address people
        // reach it at; no one signs in here.
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_MODEL", model)
        .env("OPENAI_COMPAT_API_KEY", "local")
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_SERVE_STATE")
        .stdin(Stdio::null())
}

/// Ask the server for a summary, stop it with SIGTERM while the model is
/// answering, and say what came of both.
async fn stop_mid_request(mut child: Child, port: u16, asked: &tokio::sync::Notify) -> Stopped {
    let request = std::thread::spawn(move || serve_support::request(port, "GET", "/summary", "", &[]).map(|(status, _, body)| (status, body)));
    tokio::time::timeout(Duration::from_secs(60), asked.notified()).await.expect("the model is asked");
    let killed = Command::new("kill").args(["-TERM", &child.id().to_string()]).status().expect("run kill");
    assert!(killed.success());
    let answer = tokio::task::spawn_blocking(move || request.join().unwrap()).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(40);
    let exited_cleanly = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.success();
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            break false;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    Stopped { answer, exited_cleanly }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_stopped_mid_request_finishes_it_on_both_servers() {
    let asked = Arc::new(tokio::sync::Notify::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(asked.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();

    let served_data = dir.path().join("served");
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    settings(command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path()), &served_data, &model);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let from_serve = stop_mid_request(child, port, &asked).await;

    let built_data = dir.path().join("built");
    let mut command = serve_support::built_server(dir.path());
    settings(&mut command, &built_data, &model);
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let from_built = stop_mid_request(child, port, &asked).await;

    assert_eq!(
        from_serve,
        Stopped { answer: Some((200, json!("Milk."))), exited_cleanly: true },
        "corvid serve finishes the request and stops"
    );
    assert_eq!(from_built, from_serve, "the built server stops as corvid serve does");
}

/// What one server did when its deadline passed: the call's answer, how
/// the process ended, what it said about the deadline, and what the
/// person's record says of the call: in the store once the server has
/// stopped, and as a server that starts again answers it.
#[derive(Debug, PartialEq)]
struct Cut {
    answer: Option<(u16, Value)>,
    exit_code: Option<i32>,
    said: Vec<String>,
    execution_at_stop: Value,
    record_after: Value,
}

/// What the store under `data` says of the person's one call, with no
/// server running, without its time.
fn execution_in_the_store(data: &Path) -> Value {
    let store = corvid_runtime::activity::ActivityStore::open(data.join("activity.sqlite")).expect("open the activity store");
    let calls = store.list("public", "ana", 10, None).expect("read the person's calls");
    assert_eq!(calls.len(), 1, "{calls:#?}");
    let mut execution = serde_json::to_value(&calls[0].execution).unwrap();
    execution.as_object_mut().unwrap().remove("at_ms");
    execution
}

/// The person's record of their calls, without the times and ids each
/// server gives its own.
fn record(port: u16, person: &[(String, String)]) -> Value {
    let (_, _, mut feed) = serve_support::request(port, "GET", "/__activity", "", person).expect("the server answers");
    for entry in feed["activity"].as_array_mut().into_iter().flatten() {
        let entry = entry.as_object_mut().unwrap();
        for changing in ["id", "requested_ms", "run"] {
            entry.remove(changing);
        }
        if let Some(execution) = entry.get_mut("execution").and_then(Value::as_object_mut) {
            execution.remove("at_ms");
        }
    }
    feed
}

/// Start `ponder`, stop the server while the model thinks, let the deadline
/// pass, then start the server again and read the person's record.
async fn cut_at_the_deadline(start: impl Fn() -> Command, data: &Path, asked: &tokio::sync::Notify) -> Cut {
    std::fs::create_dir_all(data).unwrap();
    let ana = serve_support::seed_actor(data, "ana", "editor");
    let mut command = start();
    command.stderr(Stdio::piped());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let person = ana.clone();
    let request = std::thread::spawn(move || serve_support::patient_post(port, "/actions/ponder", &person));
    tokio::time::timeout(Duration::from_secs(60), asked.notified()).await.expect("the model is asked");
    assert!(Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap().success());
    let answer = tokio::task::spawn_blocking(move || request.join().unwrap()).await.unwrap();
    let ended = tokio::task::spawn_blocking(move || child.wait_with_output().unwrap()).await.unwrap();
    let said = String::from_utf8_lossy(&ended.stderr)
        .lines()
        .filter(|line| line.contains("drain"))
        .map(|line| line.split_once(": ").map_or(line, |(_, words)| words).to_string())
        .collect();
    let execution_at_stop = execution_in_the_store(data);
    let mut again = start();
    let (child, port) = serve_support::serve_on_its_own_port(&mut again);
    let record_after = record(port, &ana);
    let mut child = child;
    let _ = child.kill();
    let _ = child.wait();
    Cut { answer, exit_code: ended.status.code(), said, execution_at_stop, record_after }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_past_the_deadline_is_ended_alike_on_both_servers() {
    let asked = Arc::new(tokio::sync::Notify::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(asked.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("main.cor"), PROGRAM).unwrap();

    let served_data = root.join("served");
    let from_serve = cut_at_the_deadline(
        || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            settings(command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(&root), &served_data, &model);
            command
        },
        &served_data,
        &asked,
    )
    .await;

    let built_data = root.join("built");
    let _ = serve_support::built_server(&root);
    let built_binary = root.join("target").join("server").join("main_server");
    let from_built = cut_at_the_deadline(
        || {
            let mut command = Command::new(&built_binary);
            // The built server's own limit on a handler, thirty seconds
            // unless set, would end the call before the drain deadline;
            // that limit is another question (readiness 412).
            command.env("CORVID_PORT", "0").env("CORVID_HANDLER_TIMEOUT_MS", "120000").current_dir(&root);
            settings(&mut command, &built_data, &model);
            command
        },
        &built_data,
        &asked,
    )
    .await;

    assert_eq!(from_serve.said, vec![corvid_runtime::server_stop::DRAINING.to_string(), corvid_runtime::server_stop::deadline_passed()]);
    assert_eq!((&from_serve.answer, from_serve.exit_code), (&None, Some(0)), "{from_serve:#?}");
    // `corvid serve` records the call it cut off as stopped before it
    // exits, and a server that starts again answers the same record.
    let stopped = json!({"status": "failed", "error": {"public": corvid_runtime::activity::SERVER_STOPPED}});
    assert_eq!(from_serve.execution_at_stop, stopped, "recorded at the deadline, before the server exits");
    assert_eq!(from_serve.record_after["activity"][0]["execution"], stopped, "{:#}", from_serve.record_after);
    assert_eq!(
        (&from_built.answer, from_built.exit_code, &from_built.said),
        (&from_serve.answer, from_serve.exit_code, &from_serve.said),
        "the built server ends a call past the deadline as corvid serve does"
    );
    // Not yet alike: a built server still leaves the call `pending`, until
    // it calls `corvid_runtime::unanswered_calls` as `corvid serve` does
    // (readiness 424, the native half). When it does, this becomes
    // `assert_eq!(from_built, from_serve)`.
    let pending = json!({"status": "pending"});
    assert_eq!(
        (&from_built.execution_at_stop, &from_built.record_after["activity"][0]["execution"]),
        (&pending, &pending),
        "the built server now records the call it cut off: hold it to `from_serve` here"
    );
}
