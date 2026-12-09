//! Worker tools WT-1: `corvid jobs run` and `corvid schedule run` load a
//! program's host tools as `corvid serve` does: a Rust tools library given
//! with `--with-tools-cdylib`, and a project's `tools.py`. A job that calls
//! a tool nothing implements fails by naming the tool and the flag, on
//! both commands.

mod tools_fixture;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use corvid_runtime::queue::{DurableQueueRuntime, QueueJobStatus};
use serde_json::json;
use sha2::Digest;

const JOBS: &str = "tool echo_string(value: String) -> String

agent shout(value: String) -> String:
    return echo_string(value) + \"!\"
";

const SCHEDULED: &str = "tool echo_string(value: String) -> String

agent heartbeat(label: String) -> String:
    return echo_string(label)

schedule \"* * * * * *\" zone \"UTC\" -> heartbeat(\"tick\"):
    missed: run once
    retries: 0
";

fn corvid(dir: &Path, args: &[&str], cdylib: Option<&Path>) -> Output {
    let mut command = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")));
    command.current_dir(dir).args(args);
    if let Some(cdylib) = cdylib {
        command.arg("--with-tools-cdylib").arg(cdylib);
    }
    command.output().expect("corvid runs")
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn jobs_run(dir: &Path, cdylib: Option<&Path>) -> Output {
    corvid(dir, &["jobs", "run", "--state", "jobs.sqlite", "--source", "app.cor", "--workers", "1", "--max-runtime-ms", "2000"], cdylib)
}

fn schedule_run(dir: &Path, cdylib: Option<&Path>) -> Output {
    corvid(dir, &["schedule", "run", "--source", "sched.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3000", "--poll-ms", "250"], cdylib)
}

fn queue(dir: &Path) -> DurableQueueRuntime {
    DurableQueueRuntime::open(&dir.join("jobs.sqlite")).expect("queue")
}

#[test]
fn a_job_calls_a_tool_from_the_library_jobs_run_loads() {
    let cdylib = tools_fixture::build_serve_tools_fixture();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.cor"), JOBS).unwrap();
    let job = queue(dir.path()).enqueue("shout", json!(["hello"]), 0, 0.0, None, None).unwrap();

    let run = jobs_run(dir.path(), Some(&cdylib));
    assert!(run.status.success(), "{}", said(&run));
    assert!(said(&run).contains("corvid jobs run: linked 1/1 tool(s)"), "{}", said(&run));
    let done = queue(dir.path()).get(&job.id).unwrap().unwrap();
    assert_eq!(done.status, QueueJobStatus::Succeeded, "{done:?}");
    let expected = format!("sha256:{:x}", sha2::Sha256::digest(b"\"hello!\""));
    assert_eq!(done.output_fingerprint.as_deref(), Some(expected.as_str()), "the tool's answer reached the result");
}

#[test]
fn a_scheduled_job_calls_a_tool_from_the_library_schedule_run_loads() {
    let cdylib = tools_fixture::build_serve_tools_fixture();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("sched.cor"), SCHEDULED).unwrap();

    let run = schedule_run(dir.path(), Some(&cdylib));
    let text = said(&run);
    assert!(run.status.success(), "{text}");
    assert!(text.contains("corvid schedule run: linked 1/1 tool(s)"), "{text}");
    assert!(!text.contains("succeeded=0") && text.contains("failed=0"), "a scheduled fire called the tool: {text}");
}

#[test]
fn a_tool_nothing_implements_fails_by_name_and_flag_on_jobs_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.cor"), JOBS).unwrap();
    let job = queue(dir.path()).enqueue("shout", json!(["hello"]), 0, 0.0, None, None).unwrap();

    let run = jobs_run(dir.path(), None);
    assert!(run.status.success(), "{}", said(&run));
    let failed = queue(dir.path()).get(&job.id).unwrap().unwrap();
    assert_ne!(failed.status, QueueJobStatus::Succeeded, "{failed:?}");
    let why = failed.failure_fingerprint.unwrap_or_default();
    assert!(why.contains("no handler registered for tool `echo_string`"), "{why}");
    assert!(why.contains("start `corvid jobs run` with `--with-tools-cdylib <library>`"), "{why}");
}

#[test]
fn a_tool_nothing_implements_fails_by_name_and_flag_on_schedule_run() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("sched.cor"), SCHEDULED).unwrap();

    let run = schedule_run(dir.path(), None);
    assert!(run.status.success(), "{}", said(&run));
    let failures = queue(dir.path()).list().unwrap();
    let why: Vec<String> = failures.iter().filter_map(|job| job.failure_fingerprint.clone()).collect();
    assert!(!why.is_empty(), "a scheduled fire failed: {}", said(&run));
    assert!(
        why.iter().all(|why| why.contains("`echo_string`") && why.contains("start `corvid schedule run` with `--with-tools-cdylib <library>`")),
        "{why:?}"
    );
}

#[test]
fn a_tool_the_library_lacks_is_named_when_the_worker_starts() {
    let cdylib = tools_fixture::build_serve_tools_fixture();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.cor"), format!("{JOBS}\ntool lookup_order(id: String) -> String\n")).unwrap();
    let run = jobs_run(dir.path(), Some(&cdylib));
    assert!(run.status.success(), "{}", said(&run));
    assert!(said(&run).contains("declared in app but missing from cdylib: lookup_order"), "{}", said(&run));
}
