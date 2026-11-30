//! Live fan-out progress through a real `corvid serve` (live fan-out progress
//! FP-2, FP-3): an action called with `Prefer: respond-async` answers `202`
//! with a run receipt, and its caller follows the run's progress live, reads
//! its outcome, and reconnects, while the action runs exactly once.
//!
//! The action's prompts reach a fake OpenAI-compatible server in this test,
//! which holds the prompt that mentions "held" until the test releases it and
//! fails the one that mentions "fail", and counts every call.

use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CSRF_SECRET: &str = "corvid-test-csrf-secret-0123456789";

const APP: &str = r#"identity users:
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

action summarize_each(items: List<String>) -> List<String> requires permission("board.edit"):
    return parallel for item in items, at most 1:
        answer(item)

traces: none
"#;

#[derive(Default)]
struct Provider {
    calls: AtomicUsize,
    release: tokio::sync::Notify,
}

async fn chat(State(provider): State<Arc<Provider>>, Json(request): Json<Value>) -> axum::response::Response {
    use axum::response::IntoResponse;
    provider.calls.fetch_add(1, Ordering::SeqCst);
    let text = request["messages"].to_string();
    if text.contains("held") {
        provider.release.notified().await;
    }
    if text.contains("fail") {
        return axum::http::StatusCode::BAD_REQUEST.into_response();
    }
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "ok"}}]})).into_response()
}

struct Served {
    child: Child,
    port: u16,
    data: PathBuf,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The fake provider, and a served app whose model it is, with `ana` signed
/// in as an editor and `bo` as another editor. Answers each one's headers.
async fn serve() -> (Arc<Provider>, Served, Vec<(String, String)>, Vec<(String, String)>) {
    let provider = Arc::new(Provider::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(provider.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = seed_actor(&data, "ana");
    let bo = seed_actor(&data, "bo");
    std::fs::write(&src, APP).unwrap();
    let port = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
    let child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("serve")
        .arg(&src)
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_MODEL", model)
        .env_remove("CORVID_TEST_MOCK_LLM")
        .current_dir(dir.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let served = Served { child, port, data, _dir: dir };
    let deadline = Instant::now() + Duration::from_secs(60);
    while blocking(served.port, move |port| request(port, "GET", "/healthz", "", &[])).await.is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (provider, served, ana, bo)
}

fn seed_actor(data: &Path, actor: &str) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, AuthActor, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    auth.upsert_actor(AuthActor {
        id: actor.into(),
        tenant_id: "public".into(),
        display_name: actor.into(),
        actor_kind: "user".into(),
        auth_method: "oauth".into(),
        assurance_level: "aal1".into(),
        role_fingerprint: String::new(),
        permission_fingerprint: String::new(),
        created_ms: 0,
        updated_ms: 0,
    })
    .unwrap();
    auth.grant_actor_role(actor, "editor", 1).unwrap();
    let token = format!("token-{actor}");
    let binding = format!("csrf-{actor}");
    auth.create_session(SessionCreate {
        id: format!("session-{actor}"),
        actor_id: actor.into(),
        tenant_id: "public".into(),
        raw_token: token.clone(),
        issued_ms: 1,
        expires_ms: 9_000_000_000_000,
        csrf_binding_id: binding.clone(),
    })
    .unwrap();
    let csrf = mint_csrf_token(&binding, CSRF_SECRET.as_bytes()).unwrap();
    vec![
        ("Cookie".to_string(), format!("corvid_session={token}; corvid_csrf={csrf}")),
        ("X-CSRF-Token".to_string(), csrf),
    ]
}

/// Run blocking socket work off the async test thread, so the fake provider
/// keeps answering.
async fn blocking<T: Send + 'static>(port: u16, work: impl FnOnce(u16) -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(move || work(port)).await.unwrap()
}

/// One request; answers its status, its headers (lowercased names) and its
/// body as JSON.
fn request(port: u16, method: &str, path: &str, body: &str, headers: &[(String, String)]) -> Option<(u16, Vec<(String, String)>, Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(stream, "{head}\r\n{body}").ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let (top, rest) = raw.split_once("\r\n\r\n")?;
    let mut lines = top.lines();
    let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let names = lines.filter_map(|line| line.split_once(':')).map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string())).collect();
    Some((status, names, serde_json::from_str(rest).unwrap_or(Value::String(rest.to_string()))))
}

/// A live `GET /runs/<run>/progress`, read one event at a time.
struct Progress {
    lines: BufReader<TcpStream>,
}

impl Progress {
    fn open(port: u16, path: &str, headers: &[(String, String)]) -> (u16, Self) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut head = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        write!(stream, "{head}\r\n").unwrap();
        let mut lines = BufReader::new(stream);
        let mut status_line = String::new();
        lines.read_line(&mut status_line).unwrap();
        let status = status_line.split_whitespace().nth(1).unwrap().parse().unwrap();
        loop {
            let mut line = String::new();
            lines.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
        }
        (status, Self { lines })
    }

    /// The next `progress` event's ID and data, or `None` once the stream
    /// ends. Chunked framing lines are skipped.
    fn next(&mut self) -> Option<(u64, Value)> {
        let (mut id, mut data) = (None, None);
        loop {
            let mut line = String::new();
            if self.lines.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end();
            if let Some(value) = line.strip_prefix("id:") {
                id = value.trim().parse().ok();
            } else if let Some(value) = line.strip_prefix("data:") {
                data = serde_json::from_str(value.trim()).ok();
            } else if line.is_empty() {
                if let (Some(id), Some(data)) = (id, data.take()) {
                    return Some((id, data));
                }
            } else if line == "0" {
                return None;
            }
        }
    }

    /// Events until one satisfies `until`, which is answered.
    fn until(&mut self, until: impl Fn(&Value) -> bool) -> Value {
        loop {
            let (_, data) = self.next().expect("the stream reaches the expected snapshot");
            if until(&data) {
                return data;
            }
        }
    }
}

fn counts(snapshot: &Value) -> (u64, u64, u64, u64, u64, bool) {
    let group = &snapshot["groups"][0];
    let n = |key: &str| group[key].as_u64().unwrap();
    (n("total"), n("running"), n("completed"), n("errored"), n("cancelled"), group["closed"].as_bool().unwrap())
}

fn with(headers: &[(String, String)], extra: (&str, &str)) -> Vec<(String, String)> {
    let mut all = headers.to_vec();
    all.push((extra.0.to_string(), extra.1.to_string()));
    all
}

/// Start `action` with `body` for `headers` and answer the receipt.
async fn start(served: &Served, action: &str, body: Value, headers: &[(String, String)]) -> Value {
    let headers = with(headers, ("Prefer", "respond-async"));
    let path = format!("/actions/{action}");
    let (status, names, receipt) = blocking(served.port, move |port| request(port, "POST", &path, &body.to_string(), &headers)).await.expect("the POST answers");
    assert_eq!(status, 202, "{receipt}");
    assert_eq!(receipt["kind"], "action_run", "{receipt}");
    let run = receipt["run"].as_str().unwrap();
    assert_eq!(receipt["progress"], format!("/runs/{run}/progress"));
    let location = names.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
    assert_eq!(location, Some(format!("/runs/{run}")), "the status URL is in Location");
    assert!(names.iter().any(|(name, value)| name == "cache-control" && value.contains("no-store")));
    receipt
}

/// The decisive case: with one branch held open and the other finished, a
/// subscribed caller sees one of two finished before the held branch is
/// released; the final snapshot then says `succeeded`; a reconnect reads
/// the final outcome at once; and the action ran exactly once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_caller_sees_one_of_two_finished_then_the_outcome_and_the_action_runs_once() {
    let (provider, served, ana, _) = serve().await;
    let receipt = start(&served, "summarize", json!({}), &ana).await;
    let progress_path = receipt["progress"].as_str().unwrap().to_string();
    let run = receipt["run"].as_str().unwrap().to_string();

    let (path, headers) = (progress_path.clone(), ana.clone());
    let (status, midway, mut feed) = blocking(served.port, move |port| {
        let (status, mut feed) = Progress::open(port, &path, &headers);
        let midway = feed.until(|snapshot| snapshot["groups"][0]["completed"] == 1);
        (status, midway, feed)
    })
    .await;
    assert_eq!(status, 200);
    assert_eq!(midway["state"], "running", "{midway}");
    assert_eq!(counts(&midway), (2, 1, 1, 0, 0, false), "one of two finished while the other is held: {midway}");
    assert_eq!(midway["groups"][0]["label"], "parallel");
    assert!(midway.get("result").is_none() && midway.to_string().find("Answer").is_none(), "only labels and counts: {midway}");

    provider.release.notify_one();
    let last = blocking(served.port, move |_| {
        let last = feed.until(|snapshot| snapshot["state"] != "running");
        assert!(feed.next().is_none(), "the stream closes after the final snapshot");
        last
    })
    .await;
    assert_eq!(last["state"], "succeeded", "{last}");
    assert_eq!(counts(&last), (2, 0, 2, 0, 0, true));

    // Reconnecting reads the final outcome at once, and runs nothing.
    let (path, headers) = (progress_path, ana.clone());
    let again = blocking(served.port, move |port| {
        let (_, mut feed) = Progress::open(port, &path, &headers);
        let first = feed.next().expect("the current snapshot comes first");
        assert!(feed.next().is_none());
        first
    })
    .await;
    assert_eq!(again.1["state"], "succeeded");
    let status_path = format!("/runs/{run}");
    let headers = ana.clone();
    let (status, _, outcome) = blocking(served.port, move |port| request(port, "GET", &status_path, "", &headers)).await.unwrap();
    assert_eq!(status, 200, "{outcome}");
    assert_eq!(outcome["state"], "succeeded");
    assert_eq!(outcome["result"], json!({"status": 200, "body": "ok ok"}), "{outcome}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2, "the action ran exactly once");
}

/// A failed item cancels the ones not yet started: each is counted
/// cancelled once, and the run ends `failed`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn items_cancelled_by_a_failure_are_counted_and_the_run_fails() {
    let (provider, served, ana, _) = serve().await;
    let receipt = start(&served, "summarize_each", json!({"items": ["fail", "two", "three"]}), &ana).await;
    let path = receipt["progress"].as_str().unwrap().to_string();
    let last = blocking(served.port, move |port| {
        let (_, mut feed) = Progress::open(port, &path, &ana);
        feed.until(|snapshot| snapshot["state"] != "running")
    })
    .await;
    assert_eq!(last["state"], "failed", "{last}");
    assert_eq!(counts(&last), (3, 0, 0, 1, 2, true), "{last}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1, "the cancelled items never started");
}

/// Holding a run's ID grants nothing: another person cannot read it. When
/// the caller's role is revoked, an idle subscription ends without a final
/// snapshot, and the status read is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_person_cannot_read_a_run_and_revoked_access_ends_delivery() {
    let (provider, served, ana, bo) = serve().await;
    let receipt = start(&served, "summarize", json!({}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    let path = receipt["progress"].as_str().unwrap().to_string();

    let (status_path, headers) = (format!("/runs/{run}"), bo.clone());
    let (status, _, _) = blocking(served.port, move |port| request(port, "GET", &status_path, "", &headers)).await.unwrap();
    assert_eq!(status, 404, "another person's run is not readable");
    let (other_path, headers) = (path.clone(), bo);
    let (status, _) = blocking(served.port, move |port| Progress::open(port, &other_path, &headers)).await;
    assert_eq!(status, 404);

    let (path, headers) = (path, ana.clone());
    let mut feed = blocking(served.port, move |port| {
        let (_, mut feed) = Progress::open(port, &path, &headers);
        feed.until(|snapshot| snapshot["groups"][0]["completed"] == 1);
        feed
    })
    .await;
    // The branch is still held, so nothing changes: the subscription is idle
    // when the role is revoked.
    let auth = corvid_runtime::SessionAuthRuntime::open(served.data.join("auth.sqlite")).unwrap();
    assert!(auth.revoke_actor_role("ana", "editor", 2).unwrap());
    let ended = blocking(served.port, move |_| {
        let started = Instant::now();
        let next = feed.next();
        (next, started.elapsed())
    })
    .await;
    assert!(ended.0.is_none(), "delivery ends without a final snapshot: {:?}", ended.0);
    assert!(ended.1 < Duration::from_secs(10), "revocation reaches an idle subscription promptly: {:?}", ended.1);
    let (status_path, headers) = (format!("/runs/{run}"), ana);
    let (status, _, _) = blocking(served.port, move |port| request(port, "GET", &status_path, "", &headers)).await.unwrap();
    // Revoking a role ends the session it was granted under, so the read no
    // longer authenticates at all.
    assert_eq!(status, 401, "the status read is refused once the role is gone");
    provider.release.notify_one();
}

/// An ordinary caller keeps the synchronous reply.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_caller_who_does_not_opt_in_gets_the_result_as_before() {
    let (provider, served, ana, _) = serve().await;
    provider.release.notify_one();
    let (status, _, body) = blocking(served.port, move |port| request(port, "POST", "/actions/summarize", "{}", &ana)).await.unwrap();
    assert_eq!((status, body), (200, json!("ok ok")));
}
