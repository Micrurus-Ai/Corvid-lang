//! A job that runs longer than its lease is run once, on both engines.
//!
//! `corvid jobs run` with two workers and a lease of two seconds runs a job
//! whose model call takes six. The lengths are seconds so that a loaded
//! machine, running the heartbeat late, cannot lapse the lease. Its worker keeps the lease while it
//! works (`corvid_runtime::held_lease`), so the second worker never takes
//! the job: the model is asked once, the job succeeds on its first attempt
//! and nothing fails. Before, the lease ran out mid-call, the other worker
//! ran the job again, and the first worker's result was refused.
//!
//! The same program and the same checks run on the interpreter and with
//! `[jobs] run = "native"`, where each job runs in the program's compiled
//! job runner.

use std::path::PathBuf;
use std::process::{Command, Output};

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;

const PROGRAM: &str = "prompt summarize(text: String) -> String:
    \"Summarize {text}\"

agent digest(text: String) -> String:
    return summarize(text)
";

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// Run one `digest` job under `jobs` (the `[jobs]` table of `corvid.toml`)
/// and check it ran once.
fn a_job_of_six_seconds_runs_once_under_a_lease_of_two(jobs: &str, tier: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("app.cor"), PROGRAM).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), format!("[jobs]\n{jobs}\n")).unwrap();
    let state = dir.path().join("jobs.sqlite");
    let requests = dir.path().join("requests.jsonl");
    let job = DurableQueueRuntime::open(&state).expect("queue").enqueue("digest", json!(["the quarterly report"]), 3, 0.0, None, None).unwrap();

    let mut command = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    // Only a compiled job runner links the runtime.
    if tier == "native" {
        command.env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib());
    }
    let run = command
        .current_dir(dir.path())
        .args(["jobs", "run", "--for-tests", "--state", "jobs.sqlite", "--source", "app.cor", "--workers", "2", "--lease-ttl-ms", "2000", "--max-runtime-ms", "8000"])
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "a short summary")
        .env("CORVID_TEST_MOCK_LLM_LATENCY_MS", json!({ "summarize": [6000, 6000, 6000, 6000] }).to_string())
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_MODEL", "gpt")
        .output()
        .expect("corvid runs");
    let said = said(&run);
    assert!(run.status.success(), "{said}");
    assert!(said.contains(&format!("jobs run: {tier}")), "{said}");

    let asked = std::fs::read_to_string(&requests).map(|text| text.lines().count()).unwrap_or(0);
    assert_eq!(asked, 1, "the model is asked once, by the one worker that holds the job: {said}");
    assert!(said.contains("result: succeeded=1 failed=0 waiting=0 skipped=0 total=1 lost=0"), "{said}");
    let stored = DurableQueueRuntime::open(&state).expect("queue").get(&job.id).unwrap().unwrap();
    assert_eq!((&stored.status, stored.attempts), (&QueueJobStatus::Succeeded, 1), "{stored:?}\n{said}");
}

#[test]
fn on_the_interpreter() {
    a_job_of_six_seconds_runs_once_under_a_lease_of_two("", "interpreter");
}

#[test]
fn in_a_compiled_job_runner() {
    a_job_of_six_seconds_runs_once_under_a_lease_of_two("run = \"native\"", "native");
}
