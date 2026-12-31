//! Readiness item 535: the root file and an imported module both declare
//! `nightly`. A job names an imported agent by its module
//! (`counting.nightly`), so a job of either, and a schedule of the imported
//! one, runs the agent it names, on the interpreter and as a built job
//! runner alike. Both engines once ran the first agent named `nightly`,
//! the root file's, for every one of them.

use std::path::PathBuf;
use std::process::{Command, Output};

use corvid_runtime::job_arguments::succeeded_with;
use corvid_runtime::queue::{DurableQueueRuntime, QueueJob, QueueJobStatus};
use serde_json::json;

const COUNTING: &str = "public agent nightly(label: String) -> String:\n    return \"counting \" + label\n";

const APP: &str = "import \"./counting\" use nightly as overnight

agent nightly(label: String) -> String:
    return \"root \" + label

schedule \"* * * * * *\" zone \"UTC\" -> overnight(\"tick\"):
    missed: run once
    retries: 0
";

/// A project of the two files, its `[jobs]` table `jobs`, with a job of
/// each `nightly` waiting; then `corvid schedule run` for a few seconds,
/// which fires the schedule and works every job. Returns what it said and
/// the queue's jobs.
fn run_both_files(jobs: &str) -> (String, Vec<QueueJob>) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("counting.cor"), COUNTING).unwrap();
    std::fs::write(dir.path().join("app.cor"), APP).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), format!("[jobs]\n{jobs}\n")).unwrap();
    let queue = DurableQueueRuntime::open(&dir.path().join("jobs.sqlite")).expect("queue");
    queue.enqueue("nightly", json!(["a"]), 0, 0.0, None, None).unwrap();
    queue.enqueue("counting.nightly", json!(["b"]), 0, 0.0, None, None).unwrap();
    drop(queue);
    let run: Output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .current_dir(dir.path())
        .args(["schedule", "run", "--source", "app.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3500", "--poll-ms", "250"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .output()
        .expect("corvid runs");
    let said = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert!(run.status.success(), "{said}");
    let jobs = DurableQueueRuntime::open(&dir.path().join("jobs.sqlite")).expect("queue").list().expect("jobs");
    (said, jobs)
}

/// Each job ran the agent it names: the result's fingerprint is that of the
/// value that agent returns.
fn each_job_ran_its_own_agent(said: &str, jobs: &[QueueJob]) {
    assert!(said.contains("-> counting.nightly(1 arg)"), "the schedule's job names the imported agent by its module: {said}");
    let fingerprint = |value: &str| match succeeded_with(&json!(value)) {
        corvid_runtime::worker_pool::JobOutcome::Success { output_fingerprint, .. } => output_fingerprint,
        other => panic!("{other:?}"),
    };
    let finished = |job: &QueueJob| (job.status.clone(), job.output_fingerprint.clone());
    let by_payload = |payload: serde_json::Value| jobs.iter().find(|job| job.payload == payload).unwrap_or_else(|| panic!("{jobs:?}"));
    assert_eq!(finished(by_payload(json!(["a"]))), (QueueJobStatus::Succeeded, fingerprint("root a")), "{said}");
    assert_eq!(finished(by_payload(json!(["b"]))), (QueueJobStatus::Succeeded, fingerprint("counting b")), "{said}");
    let fired: Vec<&QueueJob> = jobs.iter().filter(|job| job.payload.get("schedule_id").is_some()).collect();
    assert!(!fired.is_empty(), "the schedule fired: {said}");
    // The schedule fires every second until the run's time is up, so its
    // last fire may still be waiting or running when the run ends. That fire
    // says nothing about which agent a fire runs: every fire that ended must
    // have run the imported agent, and at least one must have ended.
    let still_to_run = |job: &QueueJob| matches!(job.status, QueueJobStatus::Pending | QueueJobStatus::Leased);
    assert!(fired.iter().any(|job| !still_to_run(*job)), "a fire of the schedule ended within the run: {said}");
    for job in fired {
        assert_eq!(job.task, "counting.nightly", "{job:?}");
        if still_to_run(job) {
            continue;
        }
        assert_eq!(finished(job), (QueueJobStatus::Succeeded, fingerprint("counting tick")), "each fire ran the imported agent, not the root file's: {said}");
    }
}

#[test]
fn each_job_runs_the_agent_it_names_on_the_interpreter() {
    let (said, jobs) = run_both_files("");
    assert!(said.contains("jobs run: interpreter"), "{said}");
    each_job_ran_its_own_agent(&said, &jobs);
}

#[test]
fn each_job_runs_the_agent_it_names_as_a_built_program() {
    let (said, jobs) = run_both_files("run = \"native\"");
    assert!(said.contains("jobs run: native"), "{said}");
    each_job_ran_its_own_agent(&said, &jobs);
}
