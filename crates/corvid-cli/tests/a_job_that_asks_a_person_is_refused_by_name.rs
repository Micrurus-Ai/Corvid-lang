//! An `ask` or a `choose` where no person can answer it is refused by name,
//! and never reads a terminal nobody is at (readiness item 379).
//!
//! - A durable job, run by `corvid jobs run`: no one waits on it. Its worker
//!   once answered a job's `ask` from its own terminal, so a job hung on a
//!   worker whose standard input was open, or took whatever stood there.
//! - A request `corvid serve` answers, and a durable run it started: the
//!   caller is at a page or a client, not at the server's terminal.
//!
//! Each worker and server here runs with its standard input held open and
//! never written, so one that read its terminal would wait on it, and the
//! test fails saying so.

mod serve_support;

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use serve_support::{request, seed_actor, with, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const ASKS: &str = r#"agent seats() -> Int:
    return ask("How many seats?", Int)

agent colour() -> String:
    return choose(["red", "blue"])
"#;

/// What a job's refused `ask` says: the question, why no one can answer it,
/// and what to do.
const JOB_ASK: &str = "nobody can answer `ask(\"How many seats?\", Int)`: a job has no person waiting on it. Ask in an action a person calls, or give the job the answer as its input when it is enqueued";

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn queue(project: &Path) -> DurableQueueRuntime {
    DurableQueueRuntime::open(&project.join("jobs.sqlite")).expect("queue")
}

/// `corvid jobs run` over the project's queue, its standard input held open.
fn work(project: &Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["jobs", "run", "--state", "jobs.sqlite", "--source", "src/main.cor", "--workers", "1", "--max-runtime-ms", "4000"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("corvid runs");
    let _terminal = child.stdin.take();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(90) {
            let _ = child.kill();
            let output = child.wait_with_output().unwrap();
            panic!("the worker never finished: it waits on its terminal. {}", said(&output));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn a_jobs_ask_and_choose_are_refused_by_name_and_the_job_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("corvid.toml"), "").unwrap();
    std::fs::write(project.join("src").join("main.cor"), ASKS).unwrap();

    let asks = queue(&project).enqueue("seats", json!([]), 0, 0.0, None, None).unwrap();
    let chooses = queue(&project).enqueue("colour", json!([]), 0, 0.0, None, None).unwrap();
    let worked = work(&project);
    assert!(worked.status.success(), "corvid jobs run: {}", said(&worked));
    assert!(!said(&worked).contains("corvid ask") && !said(&worked).contains("corvid choose"), "a job never asks the worker's terminal: {}", said(&worked));

    for (job, call) in [(&asks, JOB_ASK.to_string()), (&chooses, JOB_ASK.replace("ask(\"How many seats?\", Int)", "choose(one of 2)"))] {
        let ended = queue(&project).get(&job.id).unwrap().unwrap();
        assert_eq!(ended.status, QueueJobStatus::DeadLettered, "the job ends, refused: {ended:?}\n{}", said(&worked));
        let why = ended.failure_fingerprint.clone().unwrap_or_default();
        assert!(why.contains(&call), "the job's failure names the question and what to do: {why}");
    }
}

const SERVED: &str = r#"identity users:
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

action sort_ticket(text: String) -> String requires permission("tickets.sort"):
    team = ask("Which team?", String)
    return classify(text + team)

action seats() -> Int requires permission("tickets.sort"):
    return ask("How many seats?", Int)

server app:
    runs kept: 168 hours
    runs at once: 4

traces: none
"#;

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_served_requests_ask_and_a_durable_runs_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), SERVED).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = seed_actor(&data, "ana", "sorter");
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve")
        .arg(dir.path().join("main.cor"))
        .arg("--listen")
        .arg("127.0.0.1:0")
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", json!({ "classify": "shipping" }).to_string())
        // Held open and never written: the child keeps it while `Served` lives.
        .stdin(Stdio::piped())
        .current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let _served = Served(child);
    let deadline = Instant::now() + Duration::from_secs(60);
    while request(port, "GET", "/healthz", "", &[]).is_none() {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    let refused = json!({
        "error": "no_person_to_ask",
        "detail": "this request asked a person a question, and a served request has no one at the server to answer it; the action should take the answer as its input",
    });

    // An ordinary request answers at once, with the code and its sentence.
    let (status, _, reply) = request(port, "POST", "/actions/seats", "{}", &with(&ana, ("X-Test", "1")))
        .expect("the request is answered, not left waiting on the server's terminal");
    assert_eq!((status, reply), (500, refused.clone()));

    // A durable run ends `failed` with the same answer.
    let body = json!({ "text": "my order never came" }).to_string();
    let (status, _, receipt) = request(port, "POST", "/actions/sort_ticket", &body, &with(&ana, ("Prefer", "respond-async"))).unwrap();
    assert_eq!(status, 202, "{receipt}");
    let run = receipt["run"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(30);
    let ended = loop {
        let (status, _, now) = request(port, "GET", &format!("/runs/{run}"), "", &ana).unwrap();
        assert_eq!(status, 200, "{now}");
        if now["state"] == "failed" || now["state"] == "succeeded" {
            break now;
        }
        assert!(Instant::now() < deadline, "the run never ended: it waits on the server's terminal. {now}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(ended["state"], "failed", "{ended}");
    assert_eq!((ended["result"]["status"].clone(), ended["result"]["body"].clone()), (json!(500), refused), "{ended}");
}
