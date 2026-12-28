//! A worker killed while it runs a job takes the job's work with it, on
//! both engines. On the interpreter the job runs inside the worker, so it
//! ends with it. With `[jobs] run = "native"` the job runs in the program's
//! compiled job runner, which used to go on alone and finish the job while
//! the lease ran out and another worker took it, so the work was done
//! twice. The worker now holds the runner's input open, and the runner
//! stops, with everything it started, when that input closes.
//!
//! The job asks the model twice, one question after the other. The worker
//! is killed outright once the first question is asked; a runner that goes
//! on asks the second.
#![cfg(unix)]

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use corvid_runtime::queue::DurableQueueRuntime;
use serde_json::json;

const PROGRAM: &str = "prompt summarize(text: String) -> String:
    \"Summarize {text}\"

agent digest(text: String) -> String:
    first = summarize(text)
    return summarize(first)
";

/// How many questions the model was asked, as its log holds them.
fn asked(requests: &std::path::Path) -> usize {
    std::fs::read_to_string(requests).map(|text| text.lines().filter(|line| !line.trim().is_empty()).count()).unwrap_or(0)
}

/// Start a worker on one `digest` job, kill it once the model is asked the
/// first question, and say how many questions were asked by the time the
/// second would have been.
fn questions_after_the_worker_is_killed(tier: &str) -> usize {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("app.cor"), PROGRAM).unwrap();
    let jobs = if tier == "native" { "run = \"native\"" } else { "" };
    std::fs::write(dir.path().join("corvid.toml"), format!("[jobs]\n{jobs}\n")).unwrap();
    let requests = dir.path().join("requests.jsonl");
    DurableQueueRuntime::open(dir.path().join("jobs.sqlite")).expect("queue").enqueue("digest", json!(["the quarterly report"]), 3, 0.0, None, None).unwrap();

    let mut command = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    // Only a compiled job runner links the runtime.
    if tier == "native" {
        command.env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib());
    }
    let mut worker = command
        .current_dir(dir.path())
        .args(["jobs", "run", "--for-tests", "--state", "jobs.sqlite", "--source", "app.cor", "--workers", "1", "--lease-ttl-ms", "60000", "--max-runtime-ms", "120000"])
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "a short summary")
        .env("CORVID_TEST_MOCK_LLM_LATENCY_MS", json!({ "summarize": [3000, 3000] }).to_string())
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_MODEL", "gpt")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("corvid runs");

    // A native worker builds its job runner first.
    let deadline = Instant::now() + Duration::from_secs(600);
    while asked(&requests) == 0 {
        if Instant::now() > deadline || worker.try_wait().unwrap().is_some() {
            let _ = worker.kill();
            panic!("{tier}: the job never asked the model");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(Command::new("kill").args(["-KILL", &worker.id().to_string()]).status().unwrap().success());
    worker.wait().unwrap();
    // The first answer takes three seconds; a runner that went on asks the
    // second question then. Twice that is waited, for a loaded machine.
    std::thread::sleep(Duration::from_secs(6));
    asked(&requests)
}

#[test]
fn a_killed_worker_stops_its_job_on_the_interpreter() {
    assert_eq!(questions_after_the_worker_is_killed("interpreter"), 1, "the job went on after its worker was killed");
}

#[test]
fn a_killed_worker_stops_its_job_in_a_compiled_job_runner() {
    assert_eq!(questions_after_the_worker_is_killed("native"), 1, "the job runner went on after its worker was killed");
}
