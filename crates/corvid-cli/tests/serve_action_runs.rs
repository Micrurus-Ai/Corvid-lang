//! Live fan-out progress through a real `corvid serve` (live fan-out progress
//! FP-2, FP-3): an action called with `Prefer: respond-async` answers `202`
//! with a run receipt, and its caller follows the run's progress live, reads
//! its outcome, and reconnects, while the action runs exactly once.
//!
//! The action's prompts reach a fake OpenAI-compatible server in this test,
//! which holds the prompt that mentions "held" until the test releases it and
//! fails the one that mentions "fail", and counts every call.

mod serve_support;

use axum::{extract::State, routing::post, Json, Router};
use serve_support::{request, with, Progress, CSRF_SECRET};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};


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

action answer_twice() -> String requires permission("board.edit"):
    first = answer("held")
    second = answer("after")
    return first + " " + second

action tell(items: List<String>) -> Stream<String> requires permission("board.edit"):
    for item in items:
        yield answer(item)

traces: none
"#;

/// The size of the fake model's answer to a prompt that mentions "large".
const LARGE_ANSWER_BYTES: usize = 1024 * 1024;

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
    // A prompt that mentions "large" is answered with a megabyte of text,
    // so a few of them outgrow what a run keeps.
    let content = if text.contains("large") { "x".repeat(LARGE_ANSWER_BYTES) } else { "ok".to_string() };
    Json(json!({"choices": [{"message": {"role": "assistant", "content": content}}]})).into_response()
}

struct Served {
    child: Child,
    port: u16,
    data: PathBuf,
    /// What the server has written to its standard error, its log.
    log: Arc<Mutex<String>>,
    _dir: tempfile::TempDir,
}

impl Served {
    /// The server's log once it holds `line`, or as it is after a few
    /// seconds, for the assertion to name.
    fn log_once_it_holds(&self, line: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let log = self.log.lock().unwrap().clone();
            if log.contains(line) || Instant::now() > deadline {
                return log;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Every error a run kept in its trace ended with (`run_completed`),
    /// for an app that keeps traces under `CORVID_TEST_TRACE_DIR`.
    fn traced_run_errors(&self) -> Vec<String> {
        let Ok(runs) = std::fs::read_dir(self._dir.path().join("traces")) else { return Vec::new() };
        runs.flatten()
            .filter_map(|run| std::fs::read_to_string(run.path()).ok())
            .flat_map(|trace| trace.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).collect::<Vec<_>>())
            .filter(|event| event["kind"] == "run_completed")
            .filter_map(|event| event["error"].as_str().map(str::to_string))
            .collect()
    }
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
    serve_app(APP).await
}

/// [`serve`], serving `program`, whose traces, if it keeps them, are kept under
/// `CORVID_TEST_TRACE_DIR`, the served app's `traces` directory.
async fn serve_app(program: &str) -> (Arc<Provider>, Served, Vec<(String, String)>, Vec<(String, String)>) {
    let provider = Arc::new(Provider::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:local-model", listener.local_addr().unwrap());
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(provider.clone());
    tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let bo = serve_support::seed_actor(&data, "bo", "editor");
    std::fs::write(&src, program).unwrap();
    let (mut child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve")
            .arg(&src)
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_MODEL", model)
            .env("CORVID_TEST_TRACE_DIR", dir.path().join("traces"))
            .env_remove("CORVID_TEST_MOCK_LLM")
            .stderr(Stdio::piped())
            .current_dir(dir.path()),
    );
    let log = Arc::new(Mutex::new(String::new()));
    let stderr = child.stderr.take().expect("serve's log");
    let kept = log.clone();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(stderr).lines().map_while(Result::ok) {
            let mut log = kept.lock().unwrap();
            log.push_str(&line);
            log.push('\n');
        }
    });
    let served = Served { child, port, data, log, _dir: dir };
    (provider, served, ana, bo)
}


/// Run blocking socket work off the async test thread, so the fake provider
/// keeps answering.
async fn blocking<T: Send + 'static>(port: u16, work: impl FnOnce(u16) -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(move || work(port)).await.unwrap()
}



fn counts(snapshot: &Value) -> (u64, u64, u64, u64, u64, bool) {
    let group = &snapshot["groups"][0];
    let n = |key: &str| group[key].as_u64().unwrap();
    (n("total"), n("running"), n("completed"), n("errored"), n("cancelled"), group["closed"].as_bool().unwrap())
}


/// The newest record in the person's own activity (`GET /__activity`).
async fn newest_record(served: &Served, headers: &[(String, String)]) -> Value {
    let headers = headers.to_vec();
    let (status, _, history) = blocking(served.port, move |port| request(port, "GET", "/__activity", "", &headers)).await.unwrap();
    assert_eq!(status, 200, "{history}");
    history["activity"][0].clone()
}

/// The line the server logs for a run its person cancelled.
const STOPPED_LINE: &str = "stopped, because the person who started the run cancelled it";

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
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| {
        let (_, mut feed) = Progress::open(port, &path, &headers);
        feed.until(|snapshot| snapshot["state"] != "running")
    })
    .await;
    assert_eq!(last["state"], "failed", "{last}");
    assert_eq!(counts(&last), (3, 0, 0, 1, 2, true), "{last}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1, "the cancelled items never started");
    // An item that failed is a failure: the record says so, and the log
    // says nothing of a person stopping it.
    let record = newest_record(&served, &ana).await;
    assert_eq!(record["execution"]["status"], "failed", "{record}");
    assert!(!served.log.lock().unwrap().contains(STOPPED_LINE), "nobody stopped this run");
}

/// A run that is not a fan-out, cancelled by its person while its first
/// model call is held: that call finishes, the run stops before its next
/// call, and ends `cancelled`. The person's record of the call says
/// `cancelled`, with why, never `failed`; the server's log says the person
/// stopped it, and says nothing of a failure.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_the_person_cancelled_is_recorded_as_cancelled() {
    let (provider, served, ana, _) = serve().await;
    let receipt = start(&served, "answer_twice", json!({}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(20);
    while provider.calls.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the first call never reached the model");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (cancel_path, headers) = (format!("/runs/{run}/cancel"), ana.clone());
    let (status, _, cancelling) = blocking(served.port, move |port| request(port, "POST", &cancel_path, "", &headers)).await.unwrap();
    assert_eq!(status, 202, "{cancelling}");
    provider.release.notify_one();

    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "cancelled", "{last}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1, "the second call never ran");

    let record = newest_record(&served, &ana).await;
    assert_eq!(record["action"], "answer_twice", "{record}");
    assert_eq!(record["execution"]["status"], "cancelled", "{record}");
    assert_eq!(record["execution"]["reason"], "the person who started the run stopped it", "{record}");
    assert!(record["execution"].get("items_sent").is_none(), "a run that sent no stream carries no count: {record}");
    let log = served.log_once_it_holds(STOPPED_LINE);
    assert!(log.contains(&format!("POST /actions/answer_twice: {STOPPED_LINE}")), "{log}");
    assert!(!log.contains("POST /actions/answer_twice failed"), "nothing failed: {log}");
}

/// The run's trace keeps what it ended with: a run its person cancelled
/// ended because the person stopped it, never because a sibling failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_the_person_cancelled_is_traced_as_stopped_by_its_person() {
    let traced_app = APP.replace("traces: none", "traces:\n    location: env(\"CORVID_TEST_TRACE_DIR\")\n    keep: 720 hours");
    let (provider, served, ana, _) = serve_app(&traced_app).await;
    let receipt = start(&served, "answer_twice", json!({}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(20);
    while provider.calls.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the first call never reached the model");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (cancel_path, headers) = (format!("/runs/{run}/cancel"), ana.clone());
    let (status, _, cancelling) = blocking(served.port, move |port| request(port, "POST", &cancel_path, "", &headers)).await.unwrap();
    assert_eq!(status, 202, "{cancelling}");
    provider.release.notify_one();
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "cancelled", "{last}");

    let deadline = Instant::now() + Duration::from_secs(5);
    let errors = loop {
        let errors = served.traced_run_errors();
        if !errors.is_empty() || Instant::now() > deadline {
            break errors;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(
        errors.iter().any(|error| error.contains("the person who started the run stopped it")),
        "the run's trace says its person stopped it: {errors:?}"
    );
    assert!(!errors.iter().any(|error| error.contains("sibling")), "nothing failed: {errors:?}");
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

/// `GET /runs/<run>` for `headers`, as a page or an assistant reads it.
async fn run_status(served: &Served, run: &str, headers: &[(String, String)]) -> Value {
    let (path, headers) = (format!("/runs/{run}"), headers.to_vec());
    let (status, _, body) = blocking(served.port, move |port| request(port, "GET", &path, "", &headers)).await.expect("the status read answers");
    assert_eq!(status, 200, "{body}");
    body
}

/// Wait until the provider has been called `calls` times.
async fn provider_called(provider: &Provider, calls: usize) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while provider.calls.load(Ordering::SeqCst) < calls {
        assert!(Instant::now() < deadline, "the provider is called {calls} times");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A streamed action's run ends with its stream, not when the action hands
/// the stream over: it is `running` while items are still being sent, then
/// `succeeded` when the stream completes, `failed` when it fails, and
/// `cancelled` when its person cancels it mid-stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_streamed_actions_run_ends_with_its_stream() {
    let (provider, served, ana, _) = serve().await;

    // A stream that completes: the second item is held, so the stream is
    // open, one item sent, while the run is read.
    let receipt = start(&served, "tell", json!({"items": ["one", "held", "three"]}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    provider_called(&provider, 2).await;
    let open = run_status(&served, &run, &ana).await;
    assert_eq!(open["state"], "running", "not ended while the stream is still being sent: {open}");
    assert!(open.get("result").is_none(), "{open}");
    provider.release.notify_one();
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "succeeded", "{last}");
    let ended = run_status(&served, &run, &ana).await;
    assert_eq!(ended["state"], "succeeded", "{ended}");
    // The result says what was sent and how it ended, as JSON: the items as
    // their own values, never the stream's event text.
    assert_eq!(
        ended["result"],
        json!({"status": 200, "body": {"items": ["ok", "ok", "ok"], "items_sent": 3, "ended": "completed"}}),
        "{ended}"
    );
    let record = newest_record(&served, &ana).await;
    assert_eq!(record["execution"]["status"], "succeeded", "{record}");
    assert_eq!(record["execution"]["items_sent"], 3, "the record counts what the result counts: {record}");

    // A stream that fails after its first item ends its run failed, its
    // result keeping the item sent and the stream's own failure.
    let receipt = start(&served, "tell", json!({"items": ["one", "fail", "three"]}), &ana).await;
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "failed", "a stream that failed does not end its run succeeded: {last}");
    let ended = run_status(&served, receipt["run"].as_str().unwrap(), &ana).await;
    assert_eq!(ended["state"], "failed", "{ended}");
    let body = &ended["result"]["body"];
    assert_eq!((&body["items"], &body["items_sent"], &body["ended"]), (&json!(["ok"]), &json!(1), &json!("failed")), "{ended}");
    let record = newest_record(&served, &ana).await;
    assert_eq!(record["execution"]["status"], "failed", "{record}");
    assert_eq!(record["execution"]["items_sent"], 1, "{record}");
    assert!(body["detail"].is_string(), "a failed stream says why: {ended}");
    assert_eq!(body["detail"], record["execution"]["error"]["public"], "the result and the record give the same reason: {ended} {record}");

    // A stream its person cancels while an item is held: the held item is
    // sent, the next is never asked for, and the run ends cancelled.
    let before = provider.calls.load(Ordering::SeqCst);
    let receipt = start(&served, "tell", json!({"items": ["held", "two", "three"]}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    provider_called(&provider, before + 1).await;
    let (cancel_path, headers) = (format!("/runs/{run}/cancel"), ana.clone());
    let (status, _, cancelling) = blocking(served.port, move |port| request(port, "POST", &cancel_path, "", &headers)).await.unwrap();
    assert_eq!(status, 202, "{cancelling}");
    assert_eq!(cancelling["state"], "running", "{cancelling}");
    provider.release.notify_one();
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "cancelled", "a stream cancelled mid-way does not end its run succeeded: {last}");
    let ended = run_status(&served, &run, &ana).await;
    assert_eq!(ended["result"]["status"], 499, "{ended}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), before + 1, "the items after the cancel were never asked for");
    // The person's record says they stopped it, with the item that was sent,
    // never that it failed.
    let record = newest_record(&served, &ana).await;
    assert_eq!(record["execution"]["status"], "cancelled", "a stream its person cancelled is recorded as cancelled: {record}");
    assert_eq!(record["execution"]["reason"], "the person who started the run stopped it", "{record}");
    assert_eq!(record["execution"]["items_sent"], 1, "{record}");
}

/// The server's log tells a streamed run its person cancelled part-way from
/// a stream that failed: the first logs the person's stop and no failure,
/// as a run that is not a stream does; the second still logs a failure.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_streamed_run_its_person_cancelled_is_logged_as_stopped() {
    let (provider, served, ana, _) = serve().await;
    let failure_line = "POST /actions/tell failed";

    let receipt = start(&served, "tell", json!({"items": ["held", "two", "three"]}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    provider_called(&provider, 1).await;
    let (cancel_path, headers) = (format!("/runs/{run}/cancel"), ana.clone());
    let (status, _, cancelling) = blocking(served.port, move |port| request(port, "POST", &cancel_path, "", &headers)).await.unwrap();
    assert_eq!(status, 202, "{cancelling}");
    provider.release.notify_one();
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "cancelled", "{last}");
    let log = served.log_once_it_holds(STOPPED_LINE);
    assert!(log.contains(&format!("POST /actions/tell: {STOPPED_LINE}")), "the person's stop is logged: {log}");
    assert!(!log.contains(failure_line), "nothing failed: {log}");

    // A stream that really fails is still logged as a failure, and not as
    // anyone's stop.
    let receipt = start(&served, "tell", json!({"items": ["one", "fail", "three"]}), &ana).await;
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "failed", "{last}");
    let log = served.log_once_it_holds(failure_line);
    assert_eq!(log.matches(failure_line).count(), 1, "the failure is logged once: {log}");
    assert_eq!(log.matches(STOPPED_LINE).count(), 1, "only the cancelled run was logged as stopped: {log}");
}

/// A streamed run whose items come to more than a run keeps (8 MB) runs to
/// its end and ends as its stream did, with the count of what it sent and
/// that the items were not kept, never `cancelled` and never "the caller
/// left": nobody left. Its record counts the same items.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_streamed_run_past_what_a_run_keeps_ends_as_its_stream_did() {
    let (provider, served, ana, _) = serve().await;
    let items: Vec<String> = (0..10).map(|n| format!("large {n}")).collect();
    assert!(items.len() * LARGE_ANSWER_BYTES > 8 * 1024 * 1024, "the items outgrow what a run keeps");
    let receipt = start(&served, "tell", json!({ "items": items }), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    let ended = run_status(&served, &run, &ana).await;
    let record = newest_record(&served, &ana).await;
    assert_eq!(last["state"], "succeeded", "the stream completed, so the run did: {last} {ended} {record}");
    assert_eq!(ended["state"], "succeeded", "{ended}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 10, "every item was asked for");
    let body = &ended["result"]["body"];
    assert_eq!((&ended["result"]["status"], &body["items_sent"], &body["ended"]), (&json!(200), &json!(10), &json!("completed")), "{ended}");
    assert!(body.get("items").is_none(), "no partial list of items is given as if it were all of them: {ended}");
    assert!(
        body["items_not_kept"].as_str().is_some_and(|why| why.contains("8 MB")),
        "the result says the items were not kept, and why: {ended}"
    );
    assert_eq!(record["execution"]["status"], "succeeded", "{record}");
    assert_eq!(record["execution"]["items_sent"], 10, "{record}");
    assert!(!record.to_string().contains("the caller left"), "nobody left: {record}");
}

/// A run whose answer, not a stream, comes to more than a run keeps (8 MB)
/// ends as its action did, `succeeded` with the status it answered, and its
/// result says the answer was not kept and how large it was: never an empty
/// body given as if it were the answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_runs_answer_past_what_a_run_keeps_says_so() {
    let (provider, served, ana, _) = serve().await;
    let items: Vec<String> = (0..10).map(|n| format!("large {n}")).collect();
    let answer_at_least = (items.len() * LARGE_ANSWER_BYTES) as u64;
    assert!(answer_at_least > 8 * 1024 * 1024, "the answer outgrows what a run keeps");
    let receipt = start(&served, "summarize_each", json!({ "items": items }), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    let (path, headers) = (receipt["progress"].as_str().unwrap().to_string(), ana.clone());
    let last = blocking(served.port, move |port| Progress::open(port, &path, &headers).1.until(|snapshot| snapshot["state"] != "running")).await;
    let ended = run_status(&served, &run, &ana).await;
    assert_eq!(last["state"], "succeeded", "the action answered, so the run succeeded: {last} {ended}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 10, "every item was asked for");
    assert_eq!(ended["result"]["status"], 200, "the status is the one the action answered: {ended}");
    let body = &ended["result"]["body"];
    assert_ne!(body, &json!(""), "an empty body is not given as the answer: {ended}");
    assert!(
        body["answer_not_kept"].as_str().is_some_and(|why| why.contains("8 MB")),
        "the result says the answer was not kept, and why: {ended}"
    );
    assert!(body["answer_bytes"].as_u64().is_some_and(|bytes| bytes > answer_at_least), "the result says how large the answer was: {ended}");
}

/// Cancel a run CR-1: the person who started a fan-out cancels it while an
/// item is held. The held item finishes, as nothing in flight is
/// interrupted; the items not yet started never start; the run ends
/// `cancelled` with its counts kept. Cancelling again changes nothing, and
/// another person cannot cancel it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_starter_cancels_a_run_and_only_the_item_in_flight_finishes() {
    let (provider, served, ana, bo) = serve().await;
    let receipt = start(&served, "summarize_each", json!({"items": ["held", "two", "three"]}), &ana).await;
    let run = receipt["run"].as_str().unwrap().to_string();
    let path = receipt["progress"].as_str().unwrap().to_string();
    let (watch_path, headers) = (path.clone(), ana.clone());
    let mut feed = blocking(served.port, move |port| {
        let (_, mut feed) = Progress::open(port, &watch_path, &headers);
        feed.until(|snapshot| snapshot["groups"][0]["running"] == 1);
        feed
    })
    .await;

    let cancel_path = format!("/runs/{run}/cancel");
    let (others, path_bo) = (bo.clone(), cancel_path.clone());
    let (status, _, _) = blocking(served.port, move |port| request(port, "POST", &path_bo, "", &others)).await.unwrap();
    assert_eq!(status, 404, "another person cannot cancel the run, nor learn it exists");
    let (headers, path_ana) = (ana.clone(), cancel_path.clone());
    let (status, _, cancelling) = blocking(served.port, move |port| request(port, "POST", &path_ana, "", &headers)).await.unwrap();
    assert_eq!(status, 202, "{cancelling}");
    assert_eq!(cancelling["state"], "running", "the held item is still in flight: {cancelling}");

    provider.release.notify_one();
    let last = blocking(served.port, move |_| feed.until(|snapshot| snapshot["state"] != "running")).await;
    assert_eq!(last["state"], "cancelled", "{last}");
    assert_eq!(counts(&last), (3, 0, 1, 0, 2, true), "the held item completed and the rest were cancelled: {last}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1, "the cancelled items never called the model");

    let headers = ana.clone();
    let (status, _, again) = blocking(served.port, move |port| request(port, "POST", &cancel_path, "", &headers)).await.unwrap();
    assert_eq!(status, 200, "cancelling an ended run answers its final status: {again}");
    assert_eq!(again["state"], "cancelled");
    assert_eq!(again["result"]["status"], 499, "{again}");
    assert_eq!(again["result"]["body"]["error"], "cancelled", "{again}");

    // The person's record of the call says the same, and the log names the
    // person, not a sibling's failure.
    let record = newest_record(&served, &ana).await;
    assert_eq!(record["execution"]["status"], "cancelled", "{record}");
    assert_eq!(record["execution"]["reason"], "the person who started the run stopped it", "{record}");
    let log = served.log_once_it_holds(STOPPED_LINE);
    assert!(log.contains(&format!("POST /actions/summarize_each: {STOPPED_LINE}")), "{log}");
    assert!(!log.contains("sibling failed") && !log.contains("POST /actions/summarize_each failed"), "no sibling failed: {log}");
}
