//! A plain call belongs to its caller's connection, on both servers: when
//! the caller goes away first, the call's work stops. `corvid serve` drops
//! the call's work at its next step. A built server used to stop it only
//! for a call it recorded, a signed-in person's action, and let a route's
//! handler and a signed-out caller's action run to their end, asking the
//! model for nobody. It now stops the runner of every plain call whose
//! caller left.
//!
//! Each call asks the model twice, one question after the other. The caller
//! leaves while the first is being answered, and the model then answers; a
//! call that goes on asks the second question.
#![cfg(unix)]

mod serve_support;

use axum::{routing::post, Json, Router};
use serde_json::{json, Value};
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const PROGRAM: &str = r#"traces: none

prompt think(question: String) -> String:
    """
    Think about {question}
    """

action muse() -> String requires anyone:
    first = think("everything")
    return think(first)

server notes_app:
    route GET "/ponder" -> json String:
        first = think("everything")
        return think(first)
"#;

/// A model the test holds: it counts the questions, says when one is asked,
/// and answers only once the test lets it.
struct Model {
    asked: AtomicUsize,
    told: tokio::sync::Notify,
    answer: tokio::sync::watch::Sender<bool>,
}

async fn chat(axum::extract::State(model): axum::extract::State<Arc<Model>>) -> Json<Value> {
    model.asked.fetch_add(1, Ordering::SeqCst);
    model.told.notify_one();
    let mut may_answer = model.answer.subscribe();
    let _ = tokio::time::timeout(Duration::from_secs(300), may_answer.wait_for(|answer| *answer)).await;
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "Thought."}}]}))
}

/// Which server runs the program.
#[derive(Clone, Copy, Debug)]
enum Server {
    Serve,
    Built,
}

fn start(server: Server, root: &Path, model: &str) -> (Child, u16) {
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
        .env("CORVID_SERVE_STATE", "memory")
        .env("CORVID_MODEL", model)
        .env("OPENAI_COMPAT_API_KEY", "local")
        .env_remove("CORVID_SERVE_DATA_DIR")
        .env_remove("CORVID_TEST_MOCK_LLM")
        .stdin(Stdio::null());
    serve_support::serve_on_its_own_port(&mut command)
}

/// Send `method path` and keep the connection open, unread.
fn open(port: u16, method: &str, path: &str) -> TcpStream {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("the server listens");
    let body = if method == "POST" { "{}" } else { "" };
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    stream
}

/// Call `method path` on `server`, leave once the model is asked the first
/// question, let the model answer, and count the questions asked by the
/// time a call that went on would have asked its second.
async fn questions_after_the_caller_left(server: Server, root: &Path, method: &str, path: &str) -> usize {
    let model = Arc::new(Model { asked: AtomicUsize::new(0), told: tokio::sync::Notify::new(), answer: tokio::sync::watch::channel(false).0 });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let named = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(model.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let (mut child, port) = start(server, root, &named);
    let connection = open(port, method, path);
    tokio::time::timeout(Duration::from_secs(60), model.told.notified()).await.expect("the model is asked");
    drop(connection);
    // Time for the server to notice the caller has gone, then the model
    // answers: a call still running asks its second question.
    tokio::time::sleep(Duration::from_secs(1)).await;
    model.answer.send_replace(true);
    tokio::time::sleep(Duration::from_secs(3)).await;
    let _ = child.kill();
    let _ = child.wait();
    model.asked.load(Ordering::SeqCst)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_work_of_a_caller_that_left_stops_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let _ = serve_support::built_server(dir.path());
    let mut seen = Vec::new();
    for server in [Server::Serve, Server::Built] {
        for (method, path) in [("GET", "/ponder"), ("POST", "/actions/muse")] {
            let asked = questions_after_the_caller_left(server, dir.path(), method, path).await;
            seen.push((format!("{server:?} {method} {path}"), asked));
        }
    }
    assert!(seen.iter().all(|(_, asked)| *asked == 1), "a call went on after its caller left: {seen:?}");
}
