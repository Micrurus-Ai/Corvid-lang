//! A job runner reads and writes a table's rows as the interpreter's job
//! executor does. Each side runs the same jobs, in order, on its own
//! database made by the same migration, and every job's outcome is
//! compared: a row added, the row read back, a conflict, and a table the
//! database does not hold.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use corvid_runtime::queue::{DurableQueueRuntime, QueueJob};
use corvid_runtime::worker_pool::JobOutcome;
use corvid_vm::{DefaultJobRuntimeExecutor, JobRuntimeExecutor};
use serde_json::{json, Value};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

fn program(settings: &str) -> String {
    format!(
        "database board:\n{settings}\n\n\
         table Note in board:\n    key id: Int numbered\n    text: String\n    unique text\n\n\
         agent remember(text: String) -> String:\n    return match Note.add(text):\n        Ok(note) -> \"note \" + note.id.to_string() + \" \" + note.text\n        Err(Taken(holder)) -> \"already note \" + holder.id.to_string()\n\n\
         agent recall(id: Int) -> String:\n    return match Note.get(id):\n        Some(note) -> note.text + \" r\" + note.revision.to_string()\n        None -> \"nothing\"\n"
    )
}

/// The jobs each side runs, in order, with the outcome kind both give.
/// The runner prints each result as JSON.
fn jobs() -> Vec<(&'static str, &'static str, Value, &'static str)> {
    vec![
        ("a row added", "remember", json!(["milk"]), "success"),
        ("a second row", "remember", json!(["bread"]), "success"),
        ("a unique value taken", "remember", json!(["milk"]), "success"),
        ("a row read back", "recall", json!([2]), "success"),
        ("a row that is not there", "recall", json!([9]), "success"),
    ]
}

fn kind(outcome: &JobOutcome) -> &str {
    match outcome {
        JobOutcome::Success { .. } => "success",
        JobOutcome::Skip => "skip",
        JobOutcome::Wait { .. } => "wait",
        JobOutcome::Failure { failure_kind, .. } => failure_kind.as_str(),
    }
}

/// Each job's outcome under the interpreter's executor, on a new database,
/// migrated when `migrated`.
async fn interpreted(migrated: bool, jobs: &[(&str, &str, Value, &str)]) -> Vec<JobOutcome> {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    if migrated {
        database.create_tables(&source).await;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("board.cor");
    std::fs::write(&path, &source).unwrap();
    let ir = Arc::new(corvid_driver::compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}")));
    let queue = DurableQueueRuntime::open(&dir.path().join("queue.db")).expect("queue");
    let mut outcomes = Vec::new();
    for (_, task, payload, _) in jobs {
        let job = queue.enqueue(*task, payload.clone(), 0, 0.0, None, None).expect("enqueue");
        let executor = DefaultJobRuntimeExecutor::new(ir.clone());
        let outcome = tokio::task::spawn_blocking(move || executor.execute(&corvid_runtime::Runtime::builder().build(), &job))
            .await
            .unwrap()
            .expect("the executor runs");
        outcomes.push(outcome);
    }
    database.finish().await;
    outcomes
}

/// Each job's outcome under the built job runner, and what it printed, on
/// a new database, migrated when `migrated`.
async fn built(migrated: bool, jobs: &[(&str, &str, Value, &str)]) -> Vec<(JobOutcome, String)> {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    if migrated {
        database.create_tables(&source).await;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("board.cor");
    std::fs::write(&path, &source).unwrap();
    corvid_test_paths::linked_test_tools_staticlib();
    let build = corvid_driver::build_job_runner_to_disk(&path, &[]).expect("job runner builds");
    assert!(build.diagnostics.is_empty(), "{:#?}", build.diagnostics);
    let runner = build.output_path.expect("a runner");
    let queue_path = dir.path().join("queue.db");
    let queue = DurableQueueRuntime::open(&queue_path).expect("queue");
    let mut outcomes = Vec::new();
    for (_, task, payload, _) in jobs {
        let job = queue.enqueue(*task, payload.clone(), 0, 0.0, None, None).expect("enqueue");
        outcomes.push(run_natively(&runner, dir.path(), &queue_path, &job));
    }
    database.finish().await;
    outcomes
}

fn run_natively(runner: &PathBuf, dir: &Path, queue: &Path, job: &QueueJob) -> (JobOutcome, String) {
    let record = dir.join(format!("{}.json", job.id));
    let output = Command::new(runner)
        .env("CORVID_JOB_QUEUE", queue)
        .env("CORVID_JOB_ID", &job.id)
        .env("CORVID_JOB_OUTCOME", &record)
        .env("CORVID_DEBUG_ALLOC", "1")
        .env_remove("CORVID_TRACE_PATH")
        .output()
        .expect("run the job runner");
    let text = std::fs::read_to_string(&record).unwrap_or_else(|_| {
        panic!("no outcome recorded: {:?}\nstderr: {}", output.status, String::from_utf8_lossy(&output.stderr))
    });
    let outcome = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    (outcome, String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_reads_and_writes_rows_as_the_interpreter_does() {
    let jobs = jobs();
    let interpreted = interpreted(true, &jobs).await;
    let built = built(true, &jobs).await;
    // Equal outcomes carry equal fingerprints of each job's result.
    for (((case, _, _, expected), interpreted), (built, _)) in jobs.iter().zip(&interpreted).zip(&built) {
        assert_eq!(built, interpreted, "{case}: the runner's outcome is the interpreter's");
        assert_eq!(kind(built), *expected, "{case}: {built:?}");
    }
    let printed: Vec<&str> = built.iter().map(|(_, printed)| printed.as_str()).collect();
    assert_eq!(
        printed,
        ["\"note 1 milk\"", "\"note 2 bread\"", "\"already note 1\"", "\"bread r1\"", "\"nothing\""],
        "the rows each job wrote are there for the next"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_job_whose_table_is_missing_fails_as_the_interpreter_does() {
    let jobs = vec![("a table the database does not hold", "remember", json!(["milk"]), "")];
    let interpreted = interpreted(false, &jobs).await;
    let said = match &interpreted[0] {
        JobOutcome::Failure { failure_fingerprint, .. } => failure_fingerprint.clone(),
        other => panic!("a job that cannot reach its table fails: {other:?}"),
    };
    assert!(said.contains("table `Note` does not exist in its database yet; run `corvid migrate plan`"), "the missing table is named with the commands that create it: {said}");
    assert!(!said.contains("was created before"), "a missing table is not called a table made before `numbered`: {said}");
    // A failing job records no outcome: its worker reads the failure from
    // the exit status and the last line on stderr (`corvid jobs`).
    let (status, stderr) = built_failure(&jobs[0]).await;
    assert_eq!(status, Some(1), "{stderr}");
    let reason = said.split_once("] ").map_or(said.as_str(), |(_, reason)| reason);
    assert!(stderr.contains(reason), "the runner says what the interpreter says.\ninterpreter: {reason}\nrunner: {stderr}");
}

/// Run `job` in a built runner on a new database with no tables: its exit
/// status and what it said on stderr.
async fn built_failure(job: &(&str, &str, Value, &str)) -> (Option<i32>, String) {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("board.cor");
    std::fs::write(&path, &source).unwrap();
    corvid_test_paths::linked_test_tools_staticlib();
    let build = corvid_driver::build_job_runner_to_disk(&path, &[]).expect("job runner builds");
    let runner = build.output_path.expect("a runner");
    let queue_path = dir.path().join("queue.db");
    let queue = DurableQueueRuntime::open(&queue_path).expect("queue");
    let queued = queue.enqueue(job.1, job.2.clone(), 0, 0.0, None, None).expect("enqueue");
    let output = Command::new(&runner)
        .env("CORVID_JOB_QUEUE", &queue_path)
        .env("CORVID_JOB_ID", &queued.id)
        .env("CORVID_JOB_OUTCOME", dir.path().join("outcome.json"))
        .env_remove("CORVID_TRACE_PATH")
        .output()
        .expect("run the job runner");
    assert!(!dir.path().join("outcome.json").exists(), "a failing job records no outcome");
    database.finish().await;
    (output.status.code(), String::from_utf8_lossy(&output.stderr).to_string())
}
