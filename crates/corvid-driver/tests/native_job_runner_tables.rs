//! A job runner reads and writes a table's rows as the interpreter's job
//! executor does. Each side runs the same jobs, in order, on its own
//! database made by the same migration, and every job's outcome is
//! compared: a row added, the row read back and a conflict. A runner
//! started while a table is missing refuses before it reads its job.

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
    let dir = tempfile::tempdir().expect("tempdir");
    if migrated {
        database.migrate_tables_in(&source, dir.path()).await;
    }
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
    // Started where its migrations are, as a worker starts it.
    let output = Command::new(runner)
        .current_dir(dir)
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

/// A job runner started directly, not by `corvid jobs run`, checks the
/// program's tables before it reads its job, as the worker does before it
/// takes work: while a table is missing it refuses in the interpreter's
/// words with its own name, and leaves the job in the queue untouched.
/// Once the migration has run, the same job runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_runner_started_directly_refuses_until_its_tables_are_migrated() {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings());
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("board.cor");
    std::fs::write(&path, &source).unwrap();
    corvid_test_paths::linked_test_tools_staticlib();
    let build = corvid_driver::build_job_runner_to_disk(&path, &[]).expect("job runner builds");
    let runner = build.output_path.expect("a runner");
    let name = runner.file_stem().and_then(|stem| stem.to_str()).expect("a runner's name").to_string();

    // What the interpreter's workers check at start, in their words, with
    // the runner's name.
    let ir = corvid_driver::compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let tables = corvid_driver::program_tables(&ir, &source, &path);
    let runtime = corvid_runtime::Runtime::builder().build();
    let expected = corvid_vm::table_presence(&ir, &runtime, &tables).await.refusal(&name).expect("the interpreter refuses a missing table");
    assert!(expected.contains("`Note`") && expected.contains("corvid migrate plan"), "{expected}");

    let queue_path = dir.path().join("queue.db");
    let queue = DurableQueueRuntime::open(&queue_path).expect("queue");
    let job = queue.enqueue("remember", json!(["milk"]), 0, 0.0, None, None).expect("enqueue");
    let record = dir.path().join("outcome.json");
    let output = Command::new(&runner)
        .current_dir(dir.path())
        .env("CORVID_JOB_QUEUE", &queue_path)
        .env("CORVID_JOB_ID", &job.id)
        .env("CORVID_JOB_OUTCOME", &record)
        .env_remove("CORVID_TRACE_PATH")
        .output()
        .expect("run the job runner");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr.trim(), expected, "the runner refuses as the interpreter's workers do, with its own name");
    assert!(!record.exists(), "a refused start records no outcome");
    let untouched = queue.get(&job.id).expect("read the job").expect("the job is still there");
    assert_eq!((untouched.status, untouched.attempts), (job.status.clone(), job.attempts), "the job is left as it was");

    database.migrate_tables_in(&source, dir.path()).await;
    let (outcome, printed) = run_natively(&runner, dir.path(), &queue_path, &job);
    assert_eq!(kind(&outcome), "success", "{outcome:?}");
    assert_eq!(printed, "\"note 1 milk\"");
    database.finish().await;
}
