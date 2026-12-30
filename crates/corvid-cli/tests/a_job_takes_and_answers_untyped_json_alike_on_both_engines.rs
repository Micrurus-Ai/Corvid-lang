//! A job whose agent takes a `JsonValue` and answers one runs alike on the
//! interpreter and as a built job runner. The argument is read as the JSON
//! itself and the answer written as the JSON it holds, so both engines
//! finish the job with the same result's fingerprint. A built job runner
//! refused such an agent by name before.

use std::path::PathBuf;
use std::process::{Command, Output};

use corvid_runtime::job_arguments::succeeded_with;
use corvid_runtime::queue::{DurableQueueRuntime, QueueJob, QueueJobStatus};
use serde_json::json;

const APP: &str = "agent file_order(order: JsonValue, note: String) -> JsonValue:
    return order

agent tick(label: String) -> String:
    return label

schedule \"* * * * * *\" zone \"UTC\" -> tick(\"tick\"):
    missed: run once
    retries: 0
";

/// The job each agent is given: an order with a nested list, a float
/// written with its decimal point, a null and a quoted string.
fn order() -> serde_json::Value {
    json!({"items": [1, {"sku": "a\"b"}], "price": 2.0, "gift": null})
}

/// Run every waiting job with `corvid schedule run`, on the engine
/// `jobs` names, and return what it said and the queue's jobs.
fn run(jobs: &str) -> (String, Vec<QueueJob>) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("app.cor"), APP).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), format!("[jobs]\n{jobs}\n")).unwrap();
    let queue = DurableQueueRuntime::open(&dir.path().join("jobs.sqlite")).expect("queue");
    queue.enqueue("file_order", json!([order(), "fragile"]), 0, 0.0, None, None).unwrap();
    drop(queue);
    let run: Output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .current_dir(dir.path())
        .args(["schedule", "run", "--source", "app.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3000", "--poll-ms", "250"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .output()
        .expect("corvid runs");
    let said = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert!(run.status.success(), "{said}");
    let jobs = DurableQueueRuntime::open(&dir.path().join("jobs.sqlite")).expect("queue").list().expect("jobs");
    (said, jobs)
}

/// The job finished, with the fingerprint of the order it was given.
fn finished_with_the_order(said: &str, jobs: &[QueueJob]) -> Option<String> {
    let job = jobs.iter().find(|job| job.task == "file_order").unwrap_or_else(|| panic!("{jobs:?}"));
    assert_eq!(job.status, QueueJobStatus::Succeeded, "{said}\n{job:?}");
    let expected = match succeeded_with(&order()) {
        corvid_runtime::worker_pool::JobOutcome::Success { output_fingerprint, .. } => output_fingerprint,
        other => panic!("{other:?}"),
    };
    assert_eq!(job.output_fingerprint, expected, "the answer is the order, as the JSON it holds: {said}");
    job.output_fingerprint.clone()
}

#[test]
fn a_job_takes_and_answers_untyped_json_alike_on_both_engines() {
    let (said_interpreted, interpreted) = run("");
    assert!(said_interpreted.contains("jobs run: interpreter"), "{said_interpreted}");
    let (said_built, built) = run("run = \"native\"");
    assert!(said_built.contains("jobs run: native"), "{said_built}");
    assert!(!said_built.contains("no native JSON form"), "the built runner takes the agent: {said_built}");
    assert_eq!(
        finished_with_the_order(&said_interpreted, &interpreted),
        finished_with_the_order(&said_built, &built),
        "both engines finish the job with the same result"
    );
}
