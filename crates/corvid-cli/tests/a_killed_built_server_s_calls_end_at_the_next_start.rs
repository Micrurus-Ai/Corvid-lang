//! A built server killed while a call runs holds no lock once it is gone,
//! so a server started on the same data directory at once records the
//! call as stopped, on its first start.
//!
//! A built server's start was once held by a runner that let go when it
//! next read from the killed server's closed pipe. In that moment the
//! killed server still looked alive, and a server started at once left its
//! call `pending` for a whole run. The server holds its own lock now, and
//! the operating system lets go of it as the process ends.
#![cfg(unix)]

mod serve_support;

use axum::{routing::post, Json, Router};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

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

server notes_app:
    route GET "/ready" -> json String:
        return "ready"
"#;

/// A model that says it was asked and never answers while the test runs.
async fn chat(axum::extract::State(asked): axum::extract::State<Arc<tokio::sync::Notify>>, Json(_): Json<Value>) -> Json<Value> {
    asked.notify_one();
    tokio::time::sleep(Duration::from_secs(600)).await;
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "Done."}}]}))
}

fn server(binary: &Path, root: &Path, data: &Path, model: &str) -> Command {
    let mut command = Command::new(binary);
    command
        .current_dir(root)
        .env("CORVID_PORT", "0")
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_MODEL", model)
        .env("OPENAI_COMPAT_API_KEY", "local")
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_SERVE_STATE")
        .stdin(Stdio::null());
    command
}

/// The one start whose lock file is in `data`.
fn the_start(data: &Path) -> String {
    let starts: Vec<String> = std::fs::read_dir(data.join(corvid_runtime::unanswered_calls::STARTS_DIR))
        .expect("the server keeps its start")
        .flatten()
        .filter_map(|file| file.file_name().to_str()?.strip_suffix(".lock").map(str::to_string))
        .collect();
    assert_eq!(starts.len(), 1, "{starts:?}");
    starts[0].clone()
}

/// The person's one call, as the store says it, without its time.
fn the_call(data: &Path) -> Value {
    let store = corvid_runtime::activity::ActivityStore::open(data.join("activity.sqlite")).expect("open the activity store");
    let calls = store.list("public", "ana", 10, None).expect("read the person's calls");
    assert_eq!(calls.len(), 1, "{calls:#?}");
    let mut execution = serde_json::to_value(&calls[0].execution).unwrap();
    execution.as_object_mut().unwrap().remove("at_ms");
    execution
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_killed_built_server_s_calls_end_at_the_next_start() {
    let asked = Arc::new(tokio::sync::Notify::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(asked.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("main.cor"), PROGRAM).unwrap();
    let _ = serve_support::built_server(&root);
    let binary: PathBuf = root.join("target").join("server").join("main_server");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");

    let (mut killed, port) = serve_support::serve_on_its_own_port(&mut server(&binary, &root, &data, &model));
    let start = the_start(&data);
    let person = ana.clone();
    let _call = std::thread::spawn(move || serve_support::patient_post(port, "/actions/ponder", &person));
    tokio::time::timeout(Duration::from_secs(60), asked.notified()).await.expect("the model is asked");
    assert_eq!(the_call(&data), json!({"status": "pending"}), "the call runs");

    // Killed: nothing of the server runs its stop.
    assert!(Command::new("kill").args(["-KILL", &killed.id().to_string()]).status().unwrap().success());
    killed.wait().unwrap();
    assert!(
        !corvid_runtime::unanswered_calls::is_live(&data, &start),
        "the killed server's start holds no lock the moment the server is gone"
    );

    // Started again at once: its first start ends the call.
    let (mut next, _) = serve_support::serve_on_its_own_port(&mut server(&binary, &root, &data, &model));
    let stopped = json!({"status": "failed", "error": {"public": corvid_runtime::activity::SERVER_STOPPED}});
    assert_eq!(the_call(&data), stopped, "ended by the next start, the first time");
    let _ = next.kill();
    let _ = next.wait();
}
