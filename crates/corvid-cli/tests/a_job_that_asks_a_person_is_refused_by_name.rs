//! An `ask` or a `choose` where no person can answer it is refused by name,
//! and never reads a terminal nobody is at (readiness item 379).
//!
//! A durable job, run by `corvid jobs run`: no one waits on it. Its worker
//! once answered a job's `ask` from its own terminal, so a job hung on a
//! worker whose standard input was open, or took whatever stood there. The
//! worker here runs with its standard input held open and never written, so
//! one that read its terminal would wait on it, and the test fails saying so.
//!
//! An agent queued by name is known to be a job only when it is queued, so
//! this is refused when the question is reached. An action, a route and a
//! scheduled job that can reach a question are refused before they run, by
//! `corvid check` (E0747): `a_served_action_cannot_ask_a_terminal`.

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const ASKS: &str = r#"agent seats() -> Int:
    return ask("How many seats?", Int)

agent colour() -> String:
    return choose(["red", "blue"])
"#;

/// What a job's refused `ask` says: the question, why no one can answer it,
/// and what to do.
const JOB_ASK: &str = "nobody can answer `ask(\"How many seats?\", Int)`: a job has no person waiting on it. Give the job the answer as its input when it is enqueued";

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
