//! Durable action runs DR-1 through a real `corvid serve`: an action that
//! can reach a `with batch` prompt runs as a durable job. The contract marks
//! it `durable`, a plain POST to it is refused with `409
//! respond_async_required`, and the server refuses to start without
//! somewhere durable to keep its runs, a declared retention, or a sign-in
//! for the action to run as. DR-2 and DR-3 below run the durable run whole:
//! waiting, a restart, the result, and the progress stream. DC-1 runs up to
//! the declared `runs at once:` beside each other.

mod serve_support;

use serde_json::json;
use serve_support::{request, seed_actor, with, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

const MODEL_AND_PROMPT: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        sorter: "tickets.sort"

model fast:
    provider: openai
    name: "gpt-4o-mini"

prompt classify(text: String) -> String:
    route:
        _ -> fast
    with batch
    "Classify {text}"

prompt greet(name: String) -> String:
    route:
        _ -> fast
    "Greet {name}"

action sort_ticket(text: String) -> String requires permission("tickets.sort"):
    return classify(text)

action say_hello(name: String) -> String requires permission("tickets.sort"):
    return greet(name)

traces: none
"#;

fn program(server: &str) -> String {
    format!("{MODEL_AND_PROMPT}\n{server}")
}

const KEPT: &str = "server app:\n    runs kept: 168 hours\n    runs at once: 4\n";

fn serve_command(dir: &Path, data: Option<&Path>, port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve").arg("--for-tests")
        .arg(dir.join("main.cor"))
        .arg("--listen")
        .arg(format!("127.0.0.1:{port}"))
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env_remove("CORVID_SERVE_DATA_DIR")
        .current_dir(dir);
    if let Some(data) = data {
        command.env("CORVID_SERVE_DATA_DIR", data);
    }
    command
}

/// `corvid serve` on `source`, expected to refuse to start: its output.
fn refused_to_start(source: &str, with_data_dir: bool) -> Output {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let output = serve_command(dir.path(), with_data_dir.then_some(data.as_path()), 0).output().unwrap();
    assert!(!output.status.success(), "serve refuses to start");
    output
}

#[test]
fn a_durable_action_needs_a_data_dir_a_retention_and_a_sign_in() {
    let no_data = refused_to_start(&program(KEPT), false);
    let said = String::from_utf8_lossy(&no_data.stderr);
    assert!(said.contains("sort_ticket") && said.contains("CORVID_SERVE_DATA_DIR"), "{said}");

    let no_retention = refused_to_start(&program("server app:\n    route GET \"/health\" -> json Bool:\n        return true\n"), true);
    let said = String::from_utf8_lossy(&no_retention.stderr);
    assert!(said.contains("runs kept: 168 hours") && said.contains("never kept by default"), "{said}");

    let no_count = refused_to_start(&program("server app:\n    runs kept: 168 hours\n"), true);
    let said = String::from_utf8_lossy(&no_count.stderr);
    assert!(said.contains("runs at once: 4") && said.contains("no default"), "{said}");

    let two_counts = refused_to_start(&program(&format!("{KEPT}\nserver other:\n    runs at once: 8\n")), true);
    let said = String::from_utf8_lossy(&two_counts.stderr);
    assert!(said.contains("`runs at once:` differently"), "{said}");

    let open = program(KEPT).replace("action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):", "action sort_ticket(text: String) -> String requires anyone:");
    let said = String::from_utf8_lossy(&refused_to_start(&open, true).stderr).to_string();
    assert!(said.contains("sort_ticket") && said.contains("requires no sign-in"), "{said}");
}

#[test]
fn the_contract_marks_only_the_action_that_can_reach_a_batch_prompt() {
    let contract = corvid_driver::compile_to_application_contract_with_config(&program(KEPT), "main.cor", "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let durable = |name: &str| {
        let action = contract.actions.iter().find(|a| a.callable.name == name).unwrap();
        action.progress.as_ref().map(|progress| progress.durable)
    };
    assert_eq!(durable("sort_ticket"), Some(true));
    assert_eq!(durable("say_hello"), Some(false));
    let json = serde_json::to_value(&contract).unwrap();
    let say_hello = json["actions"].as_array().unwrap().iter().find(|a| a["name"] == "say_hello").unwrap();
    assert!(say_hello["progress"].get("durable").is_none(), "absent unless true: {say_hello}");
}

#[test]
fn a_retention_is_a_fixed_duration() {
    let errors = match corvid_driver::compile_to_ir(&program("server app:\n    runs kept: 7 days\n")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    };
    assert!(errors.iter().any(|e| e.starts_with("[E0730]") && e.contains("no fixed length")), "{errors:#?}");
}

#[test]
fn runs_at_once_is_from_1_to_256() {
    for count in ["0", "257"] {
        let errors = match corvid_driver::compile_to_ir(&program(&format!("server app:\n    runs kept: 168 hours\n    runs at once: {count}\n"))) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
        };
        assert!(errors.iter().any(|e| e.starts_with("[E0731]") && e.contains("from 1 to 256")), "{count}: {errors:#?}");
    }
    assert!(corvid_driver::compile_to_ir(&program("server app:\n    runs kept: 168 hours\n    runs at once: 256\n")).is_ok());
}

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_plain_post_to_a_durable_action_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program(KEPT)).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = seed_actor(&data, "ana", "sorter");
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve_command(dir.path(), Some(&data), 0));
    let _served = Served(child);
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    let body = json!({ "text": "my order never came" }).to_string();
    let (status, _, reply) = request(port, "POST", "/actions/sort_ticket", &body, &ana).unwrap();
    assert_eq!(status, 409, "{reply}");
    assert_eq!(reply["error"], "respond_async_required", "{reply}");

    // An ordinary action is called as before.
    let (status, _, reply) = request(port, "POST", "/actions/say_hello", &json!({ "name": "Ana" }).to_string(), &with(&ana, ("X-Test", "1"))).unwrap();
    assert_ne!(status, 409, "{reply}");
}

/// DR-2: a served app with a durable action, its model the test stand-in
/// whose batch is running (0 of 1) on its first check in a process.
struct App {
    dir: tempfile::TempDir,
    port: u16,
    served: Option<Served>,
    /// `CORVID_TEST_MOCK_LLM_LATENCY_MS`: how long the stand-in model takes
    /// to answer each prompt, to keep a run busy.
    latency: serde_json::Value,
}

impl App {
    fn data(&self) -> std::path::PathBuf {
        self.dir.path().join("state")
    }

    fn start() -> Self {
        Self::start_source(&program(KEPT))
    }

    fn start_source(source: &str) -> Self {
        Self::start_with(source, json!({}))
    }

    fn start_with(source: &str, latency: serde_json::Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), source).unwrap();
        std::fs::create_dir_all(dir.path().join("state")).unwrap();
        let mut app = Self { dir, port: 0, served: None, latency };
        app.restart();
        app
    }

    /// Stop the server, if it runs, and start it again on the same data,
    /// on a port it binds itself.
    fn restart(&mut self) {
        self.served = None;
        let (child, port) = serve_support::serve_on_its_own_port(
            serve_command(self.dir.path(), Some(&self.data()), 0)
                .env("CORVID_TEST_MOCK_LLM", "1")
                .env("CORVID_TEST_MOCK_LLM_REPLIES", json!({ "classify": "shipping" }).to_string())
                .env("CORVID_TEST_MOCK_LLM_LATENCY_MS", self.latency.to_string()),
        );
        self.port = port;
        self.served = Some(Served(child));
        let deadline = Instant::now() + Duration::from_secs(60);
        while request(self.port, "GET", "/healthz", "", &[]).is_none() {
            assert!(Instant::now() < deadline, "server did not start");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Bring every waiting run's next check forward to now, as time passing
    /// would.
    fn check_now(&self) {
        let queue = rusqlite::Connection::open(self.data().join("durable_runs").join("durable_jobs.sqlite")).unwrap();
        queue.execute("update queue_jobs set next_run_ms = 0 where status = 'provider_wait'", []).unwrap();
    }

    /// The run's status, read until `until` holds.
    fn status_until(&self, run: &str, headers: &[(String, String)], until: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let (status, _, body) = request(self.port, "GET", &format!("/runs/{run}"), "", headers).unwrap();
            assert_eq!(status, 200, "{body}");
            if until(&body) {
                return body;
            }
            assert!(Instant::now() < deadline, "the run never reached the expected state: {body}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn start_run(&self, headers: &[(String, String)]) -> String {
        let body = json!({ "text": "my order never came" }).to_string();
        let (status, response_headers, receipt) =
            request(self.port, "POST", "/actions/sort_ticket", &body, &with(headers, ("Prefer", "respond-async"))).unwrap();
        assert_eq!(status, 202, "{receipt}");
        assert_eq!(receipt["kind"], "action_run");
        let run = receipt["run"].as_str().unwrap().to_string();
        assert!(response_headers.iter().any(|(name, value)| name == "location" && value == &format!("/runs/{run}")));
        run
    }
}

/// Frontend's acceptance for durable runs, without the progress stream
/// (DR-3): started once, waiting with no counts, then with the provider's
/// counts (zero is a count), read the same after a restart, then the typed
/// result with a fixed expiry. Another person cannot see it.
#[test]
fn a_durable_run_waits_survives_a_restart_and_ends_with_its_result_and_expiry() {
    let mut app = App::start();
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let bo = seed_actor(&app.data(), "bo", "sorter");
    let run = app.start_run(&ana);

    let waiting = app.status_until(&run, &ana, |s| s["state"] == "waiting");
    assert!(waiting["waiting"]["reason"].as_str().unwrap().contains("mockbatch-"), "{waiting}");
    assert!(waiting["waiting"]["finished"].is_null() && waiting["waiting"]["total"].is_null(), "no counts before the first check: {waiting}");
    assert!(waiting["waiting"]["next_check_ms"].as_u64().unwrap() > 1_700_000_000_000, "an absolute time: {waiting}");
    assert_eq!(request(app.port, "GET", &format!("/runs/{run}"), "", &bo).unwrap().0, 404, "another person sees no run");

    app.check_now();
    let counted = app.status_until(&run, &ana, |s| s["state"] == "waiting" && s["waiting"]["total"] == 1);
    assert_eq!(counted["waiting"]["finished"], 0, "zero is a count: {counted}");

    app.restart();
    let reopened = app.status_until(&run, &ana, |s| s["state"] == "waiting");
    assert_eq!((reopened["waiting"]["finished"].clone(), reopened["waiting"]["total"].clone()), (json!(0), json!(1)), "the same run after a restart: {reopened}");

    // The restarted server checks again (running once more in this
    // process), then takes the answer.
    app.check_now();
    app.status_until(&run, &ana, |s| s["state"] == "waiting" && s["waiting"]["next_check_ms"].as_u64() > reopened["waiting"]["next_check_ms"].as_u64());
    app.check_now();
    let ended = app.status_until(&run, &ana, |s| s["state"] == "succeeded");
    assert_eq!(ended["result"]["status"], 200, "{ended}");
    assert_eq!(ended["result"]["body"], "shipping", "the action's typed result: {ended}");
    let expires = ended["expires_at_ms"].as_u64().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let kept = 168 * 60 * 60 * 1000;
    assert!(expires > now + kept - 120_000 && expires <= now + kept, "fixed from the end, at the declared retention: {ended}");
    std::thread::sleep(Duration::from_millis(50));
    let again = app.status_until(&run, &ana, |s| s["state"] == "succeeded");
    assert_eq!(again["expires_at_ms"].as_u64(), Some(expires), "reading never extends it");
}

/// A person who loses the action's permission while their run waits is
/// never run for: the run ends `failed` with `access_revoked`.
#[test]
fn a_run_whose_starter_lost_access_while_waiting_stops() {
    let app = App::start();
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let run = app.start_run(&ana);
    app.status_until(&run, &ana, |s| s["state"] == "waiting");

    let auth = corvid_runtime::SessionAuthRuntime::open(app.data().join("auth.sqlite")).unwrap();
    auth.revoke_actor_role("ana", "sorter", 2).unwrap();
    app.check_now();
    // Ana can no longer read the run either, so the store says how it ended.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let store = rusqlite::Connection::open(app.data().join("durable_runs").join("durable_runs.sqlite")).unwrap();
        let ended: Option<(String, String)> = store
            .query_row("select ended_state, result_body from durable_runs where run = ?1", [&run], |row| Ok((row.get::<_, Option<String>>(0)?.unwrap_or_default(), row.get::<_, Option<String>>(1)?.unwrap_or_default())))
            .ok();
        if let Some((state, body)) = ended.filter(|(state, _)| !state.is_empty()) {
            assert_eq!(state, "failed");
            assert!(body.contains("access_revoked"), "{body}");
            break;
        }
        assert!(Instant::now() < deadline, "the run never stopped");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// DR-3: a durable run's progress stream. The current snapshot comes first,
/// event IDs keep increasing across a restart, and the final snapshot
/// carries `succeeded`, after which the stream closes and the result is
/// read from the status URL.
#[test]
fn a_durable_runs_stream_keeps_increasing_ids_across_a_restart_and_closes_at_the_end() {
    let mut app = App::start();
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let run = app.start_run(&ana);
    app.status_until(&run, &ana, |s| s["state"] == "waiting");

    let path = format!("/runs/{run}/progress");
    let (status, mut stream) = serve_support::Progress::open(app.port, &path, &ana);
    assert_eq!(status, 200);
    let (before, snapshot) = stream.next().expect("the current snapshot first");
    assert_eq!(snapshot["state"], "waiting", "{snapshot}");
    drop(stream);

    app.restart();
    let (_, mut stream) = serve_support::Progress::open(app.port, &path, &ana);
    let (after, reopened) = stream.next().expect("the current snapshot on reconnect");
    assert!(after >= before, "IDs never go back across a restart: {before} then {after}");
    assert_eq!(reopened["state"], "waiting");

    app.check_now();
    std::thread::sleep(Duration::from_millis(1500));
    app.check_now();
    let mut last = (after, reopened);
    while let Some(event) = stream.next() {
        assert!(event.0 > last.0, "each event's ID is higher: {} then {}", last.0, event.0);
        last = event;
    }
    assert_eq!(last.1["state"], "succeeded", "the final snapshot, then the stream closes: {}", last.1);
    assert!(last.1.get("result").is_none(), "the stream carries no result; the status URL does");
}

/// A durable run that does not finish (here, a division by zero) is tried
/// again as its agent's `@retry` says, then ends `failed`. Without `@retry`
/// it is tried once. Every attempt is one more run of the same job.
#[test]
fn a_durable_run_that_fails_to_run_is_retried_as_its_retry_says() {
    let risky = |retry: &str| {
        program(KEPT).replace(
            "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n    return classify(text)",
            &format!("{retry}action sort_ticket(text: String, divisor: Int) -> String requires permission(\"tickets.sort\"):\n    ratio = 10 / divisor\n    return classify(text + ratio.to_string())"),
        )
    };
    for (retry, attempts) in [("@retry(max_attempts: 3, backoff: linear 10)\n", 3), ("", 1)] {
        let app = App::start_source(&risky(retry));
        let ana = seed_actor(&app.data(), "ana", "sorter");
        let body = json!({ "text": "late", "divisor": 0 }).to_string();
        let (status, _, receipt) = request(app.port, "POST", "/actions/sort_ticket", &body, &with(&ana, ("Prefer", "respond-async"))).unwrap();
        assert_eq!(status, 202, "{receipt}");
        let run = receipt["run"].as_str().unwrap().to_string();
        let ended = app.status_until(&run, &ana, |s| s["state"] == "failed");
        assert!(ended["result"]["status"].as_u64().unwrap() >= 400, "{ended}");
        let queue = rusqlite::Connection::open(app.data().join("durable_runs").join("durable_jobs.sqlite")).unwrap();
        let made: i64 = queue.query_row("select attempts from queue_jobs", [], |row| row.get(0)).unwrap();
        assert_eq!(made as u64, attempts, "{retry:?}: {ended}");
    }
}

/// DC-1: with `runs at once: 2`, two busy runs work beside each other and
/// the third waits `queued` for a slot. Each run is kept busy by an ordinary
/// prompt the stand-in model takes seconds to answer, before its batch.
#[test]
fn runs_at_once_runs_that_many_beside_each_other_and_queues_the_next() {
    let source = program("server app:\n    runs kept: 168 hours\n    runs at once: 2\n")
        .replace("    return classify(text)", "    return classify(greet(text))");
    let app = App::start_with(&source, json!({ "greet": [6000, 6000, 6000] }));
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let runs: Vec<String> = (0..3).map(|_| app.start_run(&ana)).collect();

    let deadline = Instant::now() + Duration::from_secs(30);
    let states = loop {
        let states: Vec<String> = runs
            .iter()
            .map(|run| request(app.port, "GET", &format!("/runs/{run}"), "", &ana).unwrap().2["state"].as_str().unwrap().to_string())
            .collect();
        assert!(states.iter().filter(|state| *state == "running").count() <= 2, "never more than declared: {states:?}");
        if states.iter().filter(|state| *state == "running").count() == 2 {
            break states;
        }
        assert!(Instant::now() < deadline, "two runs never worked at once: {states:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(states.iter().filter(|state| *state == "queued").count(), 1, "the third waits for a slot: {states:?}");

    // Once a busy run reaches its batch and waits, it frees its slot, and
    // the third runs.
    app.status_until(&runs[2], &ana, |s| s["state"] == "running" || s["state"] == "waiting");
}

/// Live fan-out progress FP-4: a durable run that fans out reports its
/// group, the same `groups` an in-memory run reports, and keeps it: a page
/// that reads after a restart sees the counts the run reached, never fewer,
/// and the run ends with every branch counted.
#[test]
fn a_durable_runs_fan_out_is_kept_across_a_restart_and_never_goes_back() {
    let source = program(KEPT).replace(
        "traces: none",
        "action sort_all(texts: List<String>) -> List<String> requires permission(\"tickets.sort\"):\n    return parallel for text in texts, at most 2:\n        classify(text)\n\ntraces: none",
    );
    let mut app = App::start_source(&source);
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let body = json!({ "texts": ["late", "broken"] }).to_string();
    let (status, _, receipt) = request(app.port, "POST", "/actions/sort_all", &body, &with(&ana, ("Prefer", "respond-async"))).unwrap();
    assert_eq!(status, 202, "{receipt}");
    let run = receipt["run"].as_str().unwrap().to_string();

    let waiting = app.status_until(&run, &ana, |s| s["state"] == "waiting" && s["groups"].as_array().is_some_and(|g| !g.is_empty()));
    let group = &waiting["groups"][0];
    assert_eq!((group["id"].clone(), group["total"].clone()), (json!("g1"), json!(2)), "the fan-out's group: {waiting}");
    assert_eq!(group["label"], "parallel for text", "{waiting}");

    app.restart();
    let reopened = app.status_until(&run, &ana, |s| s["state"] == "waiting");
    assert_eq!(reopened["groups"][0]["total"], 2, "the group read after a restart: {reopened}");
    let ended_before = |s: &serde_json::Value| {
        let g = &s["groups"][0];
        g["completed"].as_u64().unwrap_or(0) + g["errored"].as_u64().unwrap_or(0) + g["cancelled"].as_u64().unwrap_or(0)
    };
    assert!(ended_before(&reopened) >= ended_before(&waiting), "never fewer ended after a restart: {waiting} then {reopened}");

    // A waiting run's unwound branches are not failures.
    assert_eq!((reopened["groups"][0]["errored"].clone(), reopened["groups"][0]["closed"].clone()), (json!(0), json!(false)), "{reopened}");

    // Each check of the provider's batches moves the run on, until it ends.
    let deadline = Instant::now() + Duration::from_secs(60);
    let done = loop {
        app.check_now();
        let (_, _, now) = request(app.port, "GET", &format!("/runs/{run}"), "", &ana).unwrap();
        if now["state"] == "succeeded" || now["state"] == "failed" {
            break now;
        }
        assert!(Instant::now() < deadline, "the run never ended: {now}");
        std::thread::sleep(Duration::from_millis(200));
    };
    let group = &done["groups"][0];
    assert_eq!((group["completed"].clone(), group["closed"].clone()), (json!(2), json!(true)), "every branch counted at the end: {done}");
    // One answer per item, in input order. The test's stand-in model holds a
    // single reply for `classify`, so only the first is "shipping".
    assert_eq!(done["result"]["body"].as_array().map(Vec::len), Some(2), "{done}");
    assert_eq!(done["result"]["body"][0], "shipping", "{done}");
}

/// Cancel a run CR-1: a durable run waiting on its provider's batch is
/// cancelled in the queue and ends `cancelled` at once; a restart never runs
/// it again.
#[test]
fn a_waiting_durable_run_is_cancelled_and_never_runs_again() {
    let mut app = App::start();
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let run = app.start_run(&ana);
    app.status_until(&run, &ana, |s| s["state"] == "waiting");
    let (status, _, cancelled) = request(app.port, "POST", &format!("/runs/{run}/cancel"), "", &ana).unwrap();
    assert_eq!(status, 200, "{cancelled}");
    assert_eq!(cancelled["state"], "cancelled", "{cancelled}");
    assert_eq!(cancelled["result"]["status"], 499, "{cancelled}");
    // The person's record of the call ends with it: cancelled, not left
    // waiting, and not failed.
    let (status, _, history) = request(app.port, "GET", "/__activity", "", &ana).unwrap();
    assert_eq!(status, 200, "{history}");
    assert_eq!(history["activity"][0]["execution"]["status"], "cancelled", "{history}");
    assert_eq!(history["activity"][0]["execution"]["reason"], "the person who started the run stopped it", "{history}");

    app.restart();
    app.check_now();
    std::thread::sleep(Duration::from_millis(1500));
    let after = app.status_until(&run, &ana, |s| s["state"] != "waiting");
    assert_eq!(after["state"], "cancelled", "the queue never runs it again: {after}");
    let queue = rusqlite::Connection::open(app.data().join("durable_runs").join("durable_jobs.sqlite")).unwrap();
    let status: String = queue.query_row("select status from queue_jobs", [], |row| row.get(0)).unwrap();
    assert_eq!(status, "canceled");
}

/// `corvid act --server` (assistant authority B11-5a) on a durable action:
/// the command starts it as a run with the person's grant, follows it while
/// it waits on the provider's batch, and prints its result when it ends.
#[test]
fn corvid_act_starts_a_durable_run_and_prints_its_result() {
    let source = program(KEPT)
        .replace("        sorter: \"tickets.sort\"\n", "        sorter: \"tickets.sort\"\n    delegation: up_to 8 hours\n")
        .replace(
            "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n",
            "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n    assistants: allow \"Sort a support ticket.\"\n",
        );
    let app = App::start_source(&source);
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let grant = json!({"label": "Terminal", "actions": [{"action": "sort_ticket", "mode": "allow"}], "expires_in_secs": 3600}).to_string();
    let (status, _, made) = request(app.port, "POST", "/__delegations", &grant, &ana).unwrap();
    assert_eq!(status, 201, "{made}");
    let token_file = app.dir.path().join("grant.txt");
    std::fs::write(&token_file, made["token"].as_str().unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    // On Windows, the file keeps only its owner's access, as `corvid act`
    // requires of a token file.
    #[cfg(windows)]
    {
        let me = format!("{}:F", std::env::var("USERNAME").unwrap());
        let locked = std::process::Command::new("icacls").arg(&token_file).args(["/inheritance:r", "/grant:r", &me]).output().unwrap();
        assert!(locked.status.success(), "{}", String::from_utf8_lossy(&locked.stderr));
    }

    let mut act = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("act")
        .arg("--file")
        .arg(app.dir.path().join("main.cor"))
        .arg("--server")
        .arg(format!("http://127.0.0.1:{}", app.port))
        .arg("--token-file")
        .arg(&token_file)
        .args(["sort_ticket", "--text", "my order never came"])
        .current_dir(app.dir.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // The stand-in provider's batch finishes only as its checks come due;
    // bring each forward until the command has the result.
    let deadline = Instant::now() + Duration::from_secs(120);
    while act.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "corvid act never finished");
        app.check_now();
        std::thread::sleep(Duration::from_millis(200));
    }
    let out = act.wait_with_output().unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{stderr}");
    assert_eq!(stdout.trim(), "\"shipping\"", "the run's typed result, as a synchronous call prints it");
    assert!(stderr.contains("started") && stderr.contains("/runs/"), "says which run and where to read it: {stderr}");
    // Each state it read is shown once; how many it sees depends on how
    // fast the stand-in's batch finishes, so only the order is fixed: at
    // least one state before the end, then `succeeded`.
    let states: Vec<&str> = stderr.lines().skip(1).collect();
    assert!(states.len() >= 2 && states.last() == Some(&"succeeded"), "shows the run's states as it reads them: {stderr}");
    assert!(states[..states.len() - 1].iter().all(|s| ["queued", "running", "waiting"].iter().any(|w| s.starts_with(w))), "{stderr}");
}

/// DC-2: `runs at once: N` among an action's first lines is refused where
/// it could limit nothing: on an action that does not run as a durable job,
/// above the server's own count, and outside 1 to 256.
#[test]
fn an_actions_own_count_is_refused_where_it_could_limit_nothing() {
    let on_plain = program(KEPT).replace(
        "action say_hello(name: String) -> String requires permission(\"tickets.sort\"):\n",
        "action say_hello(name: String) -> String requires permission(\"tickets.sort\"):\n    runs at once: 1\n",
    );
    let said = String::from_utf8_lossy(&refused_to_start(&on_plain, true).stderr).to_string();
    assert!(said.contains("say_hello") && said.contains("does not run as a durable job"), "{said}");

    let above = program(KEPT).replace(
        "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n",
        "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n    runs at once: 9\n",
    );
    let said = String::from_utf8_lossy(&refused_to_start(&above, true).stderr).to_string();
    assert!(said.contains("sort_ticket") && said.contains("more than the server's `runs at once: 4`"), "{said}");

    let zero = program(KEPT).replace(
        "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n",
        "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n    runs at once: 0\n",
    );
    let errors = corvid_driver::compile_to_ir(&zero).expect_err("out of range");
    assert!(errors.iter().any(|e| e.code == "E0731" && e.message.contains("action `sort_ticket`")), "{errors:#?}");
}

/// DC-2: an action limited to one run at a time keeps its second run
/// `queued`, while a run of another durable action takes one of the
/// server's free slots beside it.
#[test]
fn an_action_at_its_own_count_waits_while_another_action_runs() {
    let source = program(KEPT)
        .replace("    return classify(text)", "    return classify(greet(text))")
        .replace(
            "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n",
            "action sort_ticket(text: String) -> String requires permission(\"tickets.sort\"):\n    runs at once: 1\n",
        )
        + "\naction sort_urgent(text: String) -> String requires permission(\"tickets.sort\"):\n    return classify(greet(text))\n";
    let app = App::start_with(&source, json!({ "greet": [6000, 6000, 6000] }));
    let ana = seed_actor(&app.data(), "ana", "sorter");
    let first = app.start_run(&ana);
    let second = app.start_run(&ana);
    let body = json!({ "text": "the site is down" }).to_string();
    let (status, _, receipt) = request(app.port, "POST", "/actions/sort_urgent", &body, &with(&ana, ("Prefer", "respond-async"))).unwrap();
    assert_eq!(status, 202, "{receipt}");
    let urgent = receipt["run"].as_str().unwrap().to_string();

    let state = |run: &str| request(app.port, "GET", &format!("/runs/{run}"), "", &ana).unwrap().2["state"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (a, b, c) = (state(&first), state(&second), state(&urgent));
        assert!(!(a == "running" && b == "running"), "never two `sort_ticket` runs at once: {a} {b}");
        if c == "running" && (a == "running" || b == "running") {
            assert!(a == "queued" || b == "queued", "the other `sort_ticket` run waits: {a} {b}");
            break;
        }
        assert!(Instant::now() < deadline, "the urgent run never ran beside a ticket run: {a} {b} {c}");
        std::thread::sleep(Duration::from_millis(50));
    }
}
