//! A durable job that runs again writes nothing twice: each table
//! operation it finished is answered from its record, with the row it was
//! given then, number and revision included. Each test fails a job after
//! one kind of write, runs it again, and reads the table as plain SQL.
//!
//! A write's record is kept in the table's own database and commits with
//! the write, so a job stopped at any moment has either both or neither:
//! one test makes the record impossible to write and finds no row, and one
//! kills a built program after its write and runs the job again. A built
//! program and the interpreter read each other's records. A job whose
//! journal an earlier release wrote, with no table operation in it, still
//! resumes.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::queue::{DurableQueueRuntime, JobCheckpointKind};
use corvid_runtime::{Runtime, RuntimeBuilder};
use corvid_vm::Value;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// The table of the records a durable job's writes leave in their database.
const RECORDS: &str = "corvid_job_writes";

/// `Entry` is numbered, `Note` is numbered with a `unique` rule, `Shelf`
/// is keyed by the program. `answer` is the step after the write: a tool
/// that fails the first time it runs.
fn program(settings: &str, main: &str) -> String {
    format!(
        "database board:\n{settings}\n\n\
         table Entry in board:\n    key id: Int numbered\n    text: String\n\n\
         table Note in board:\n    key id: Int numbered\n    text: String\n    unique text\n\n\
         table Shelf in board:\n    key shelf: Int\n    title: String\n\n\
         tool answer() -> Int\n\n\
         agent noted(text: String) -> String:\n    return match Note.add(text):\n        Ok(note) -> \"note \" + note.id.to_string() + \" r\" + note.revision.to_string()\n        Err(Taken(holder)) -> \"taken by note \" + holder.id.to_string()\n\n\
         agent inserted(row: Shelf) -> String:\n    return match Shelf.insert(row):\n        Ok(stored) -> \"inserted r\" + stored.revision.to_string()\n        Err(Taken(holder)) -> \"taken by \" + holder.title\n\n\
         agent saved(row: Shelf) -> String:\n    return match Shelf.save(row):\n        Ok(stored) -> \"saved \" + stored.title + \" r\" + stored.revision.to_string()\n        Err(conflict) -> described(conflict)\n\n\
         agent deleted(row: Shelf) -> String:\n    return match Shelf.delete(row):\n        Ok(gone) -> \"deleted \" + gone.title\n        Err(conflict) -> described(conflict)\n\n\
         agent described(conflict: Conflict<Shelf>) -> String:\n    return match conflict:\n        Changed(row) -> \"changed to r\" + row.revision.to_string() + \" \" + row.title\n        Deleted -> \"already gone\"\n        Taken(holder) -> \"taken by \" + holder.title\n\n\
         agent title_of(shelf: Int) -> String:\n    return match Shelf.get(shelf):\n        Some(found) -> found.title\n        None -> \"nothing\"\n\n\
         agent marked(shelf: Int) -> String:\n    return match Shelf.get(shelf):\n        Some(found) -> saved(Shelf(found.shelf, found.title + \"!\", found.revision))\n        None -> \"nothing\"\n\n\
         {main}"
    )
}

const ADD: &str = "agent main() -> String:\n    entry = Entry.add(\"milk\")\n    step = answer()\n    return \"entry \" + entry.id.to_string() + \" r\" + entry.revision.to_string()\n";
const ADD_UNIQUE: &str = "agent main() -> String:\n    first = noted(\"milk\")\n    step = answer()\n    return first\n";
const INSERT: &str = "agent main() -> String:\n    first = inserted(Shelf(1, \"Reading\"))\n    step = answer()\n    return first\n";
const SAVE: &str = "agent main() -> String:\n    first = marked(1)\n    step = answer()\n    return first\n";
const DELETE: &str = "agent main() -> String:\n    first = deleted(Shelf(1, \"Reading\", 1))\n    step = answer()\n    return first\n";
const READ: &str = "agent main() -> String:\n    first = title_of(1)\n    step = answer()\n    return first + \" then \" + title_of(1)\n";
const IN_A_BLOCK: &str = "agent main() -> String:\n    ids = \"\"\n    atomic:\n        first = Entry.add(\"milk\")\n        second = Entry.add(\"bread\")\n        ids = first.id.to_string() + \",\" + second.id.to_string()\n    step = answer()\n    return ids\n";
/// A block that fails after its write while shelf 1 is not there.
const FAILS_IN_A_BLOCK: &str = "agent gate() -> Int:\n    return match Shelf.get(1):\n        Some(_) -> 1\n        None -> 0\n\nagent main() -> String:\n    ids = \"\"\n    atomic:\n        first = Entry.add(\"milk\")\n        through = 10 / gate()\n        ids = first.id.to_string()\n    return ids\n";
const READS_ITS_WRITE_IN_A_BLOCK: &str = "agent main() -> String:\n    said = \"\"\n    atomic:\n        before = title_of(1)\n        first = marked(1)\n        said = before + \" | \" + first + \" | \" + title_of(1)\n    step = answer()\n    return said\n";

/// `answer`, failing the first time it is called across the runtimes that
/// share `attempts`.
fn with_answer(builder: RuntimeBuilder, attempts: &Arc<AtomicUsize>) -> RuntimeBuilder {
    let attempts = attempts.clone();
    builder.tool("answer", move |_args| {
        let attempts = attempts.clone();
        async move {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(corvid_runtime::RuntimeError::ToolFailed { tool: "answer".into(), message: "not yet".into() })
            } else {
                Ok(json!(7))
            }
        }
    })
}

struct Job {
    queue: Arc<DurableQueueRuntime>,
    id: String,
}

impl Job {
    fn new() -> Self {
        let queue = Arc::new(DurableQueueRuntime::open_in_memory().expect("queue"));
        let id = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue").id;
        Self { queue, id }
    }

    /// A job in a queue kept in a file, which a built program can open.
    fn at(path: &Path) -> Self {
        let queue = Arc::new(DurableQueueRuntime::open(path).expect("queue"));
        let id = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue").id;
        Self { queue, id }
    }

    fn bind(&self, runtime: Runtime) -> Runtime {
        runtime.with_durable_job(self.queue.clone(), self.id.clone())
    }

    /// The labels of the calls the job's journal holds, in the order they
    /// were recorded.
    fn journaled(&self) -> Vec<String> {
        self.queue.resume_state(&self.id).unwrap().checkpoints.into_iter().filter(|c| c.kind == JobCheckpointKind::CallResult).map(|c| c.label).collect()
    }
}

/// One program on one new database, its tables made as a migration makes
/// them.
struct Board {
    database: TestDatabase,
    dir: tempfile::TempDir,
    path: PathBuf,
    source: String,
    ir: corvid_ir::IrFile,
}

impl Board {
    async fn on(database: TestDatabase, main: &str) -> Self {
        let source = program(&database.settings(), main);
        let dir = tempfile::tempdir().expect("tempdir");
        database.migrate_tables_in(&source, dir.path()).await;
        let path = dir.path().join("main.cor");
        std::fs::write(&path, &source).unwrap();
        let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        Self { database, dir, path, source, ir }
    }

    async fn sqlite(main: &str) -> Self {
        Self::on(TestDatabase::sqlite(), main).await
    }

    /// Each row of `query`, its columns as text joined by a space, read as
    /// plain SQL.
    async fn rows(&self, query: &str) -> Vec<String> {
        match &self.database {
            TestDatabase::Sqlite { path, .. } => {
                let connection = rusqlite::Connection::open(path).expect("open");
                let mut statement = connection.prepare(query).expect("the query reads");
                let columns = statement.column_count();
                let rows = statement
                    .query_map([], |row| {
                        let cells: Vec<String> = (0..columns)
                            .map(|at| match row.get_ref(at).unwrap() {
                                rusqlite::types::ValueRef::Integer(number) => number.to_string(),
                                rusqlite::types::ValueRef::Text(text) => String::from_utf8_lossy(text).to_string(),
                                other => format!("{other:?}"),
                            })
                            .collect();
                        Ok(cells.join(" "))
                    })
                    .expect("rows");
                rows.map(|row| row.expect("a row")).collect()
            }
            TestDatabase::Postgres { client, .. } => {
                // A row as PostgreSQL writes a record, `(1,milk,1)`, in
                // column order.
                let text = format!("SELECT q::text FROM ({query}) q");
                let rows = client.query(&text, &[]).await.expect("the query reads");
                rows.iter().map(|row| row.get::<_, &str>(0).trim_matches(|c| c == '(' || c == ')').replace(',', " ")).collect()
            }
        }
    }

    async fn entries(&self) -> Vec<String> {
        self.rows("SELECT \"id\", \"text\", \"revision\" FROM \"Entry\" ORDER BY \"id\"").await
    }

    async fn shelves(&self) -> Vec<String> {
        self.rows("SELECT \"shelf\", \"title\", \"revision\" FROM \"Shelf\" ORDER BY \"shelf\"").await
    }

    /// The operations `job`'s record in the database holds (kept under its
    /// queue's identity and its number), as their
    /// labels name them (`table:Entry.add`), in label order.
    async fn recorded(&self, job: &Job) -> Vec<String> {
        let labels = self.rows(&format!("SELECT \"label\" FROM \"{RECORDS}\" WHERE \"job\" LIKE '%/{}' ORDER BY \"label\"", job.id)).await;
        labels.iter().map(|label| label.split('/').nth(1).unwrap_or_default().to_string()).collect()
    }

    /// Run the job, which fails at `answer`; run it again, which finishes.
    /// Each attempt runs on a runtime of its own, as each attempt of a job
    /// does. `between` runs after the first attempt.
    async fn fails_then_runs_again(&self, job: &Job, between: impl std::future::Future<Output = ()>) -> String {
        let attempts = Arc::default();
        let first = run_ir_with_runtime(&self.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await;
        let error = first.expect_err("the first attempt fails at `answer`").to_string();
        assert!(error.contains("not yet"), "{error}");
        between.await;
        text(run_ir_with_runtime(&self.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await.expect("the second attempt finishes"))
    }

    /// What one run outside a job answers, on a new database of the same
    /// engine after `seed`: what the retried job's answer is held to.
    async fn one_run(&self, main: &str, seed: &str) -> (String, Vec<String>, Vec<String>) {
        let database = match &self.database {
            TestDatabase::Sqlite { .. } => TestDatabase::sqlite(),
            TestDatabase::Postgres { .. } => TestDatabase::every_engine().await.pop().expect("Postgres"),
        };
        let other = Board::on(database, main).await;
        if !seed.is_empty() {
            other.database.execute(seed).await;
        }
        let answered = Arc::new(AtomicUsize::new(1));
        let answer = text(run_ir_with_runtime(&other.ir, None, vec![], &with_answer(Runtime::builder(), &answered).build()).await.expect("runs"));
        let left = (answer, other.entries().await, other.shelves().await);
        other.database.finish().await;
        left
    }
}

fn text(value: Value) -> String {
    match value {
        Value::String(text) => text.to_string(),
        other => panic!("main answers text, not {other:?}"),
    }
}

const SEEDED_SHELF: &str = "INSERT INTO \"Shelf\" (\"shelf\", \"title\", \"revision\") VALUES (1, 'Reading', 1);";

/// Each kind of write, on every engine: the retried job answers what one
/// run answers and leaves the table as one run leaves it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_kind_of_write_is_made_once() {
    let mut wrong = Vec::new();
    for (kind, main, seed, expected) in [
        ("add", ADD, "", "entry 1 r1"),
        ("add with a unique rule", ADD_UNIQUE, "", "note 1 r1"),
        ("insert", INSERT, "", "inserted r1"),
        ("save", SAVE, SEEDED_SHELF, "saved Reading! r2"),
        ("delete", DELETE, SEEDED_SHELF, "deleted Reading"),
        ("two adds in an atomic block", IN_A_BLOCK, "", "1,2"),
        ("a read and a write in an atomic block", READS_ITS_WRITE_IN_A_BLOCK, SEEDED_SHELF, "Reading | saved Reading! r2 | Reading!"),
    ] {
        for database in TestDatabase::every_engine().await {
            let engine = database.label();
            let board = Board::on(database, main).await;
            if !seed.is_empty() {
                board.database.execute(seed).await;
            }
            let job = Job::new();
            let answer = board.fails_then_runs_again(&job, async {}).await;
            let left = (answer, board.entries().await, board.shelves().await);
            let one_run = board.one_run(main, seed).await;
            assert_eq!(one_run.0, expected, "{kind} on {engine}: what one run answers");
            if left != one_run {
                wrong.push(format!("{kind} on {engine}: the retried job left {left:?}, one run leaves {one_run:?}"));
            }
            board.database.finish().await;
        }
    }
    assert!(wrong.is_empty(), "a retried job answers and leaves what one run does:\n{}", wrong.join("\n"));
}

/// A block the first attempt left by failing was undone, so neither its
/// write nor its read has a record, and the job that runs again makes
/// both: one row. On PostgreSQL the number the undone row was given is
/// not given again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_in_a_block_that_was_undone_is_made_by_the_next_attempt() {
    for database in TestDatabase::every_engine().await {
        let engine = database.label();
        let board = Board::on(database, FAILS_IN_A_BLOCK).await;
        let job = Job::new();
        let failed = run_ir_with_runtime(&board.ir, None, vec![], &job.bind(Runtime::builder().build())).await;
        failed.expect_err("the block fails while the shelf is not there");
        assert_eq!(board.entries().await, Vec::<String>::new(), "on {engine}: the block was undone");
        board.database.execute(SEEDED_SHELF).await;
        text(run_ir_with_runtime(&board.ir, None, vec![], &job.bind(Runtime::builder().build())).await.expect("the job runs again"));
        text(run_ir_with_runtime(&board.ir, None, vec![], &job.bind(Runtime::builder().build())).await.expect("and once more"));
        assert_eq!(board.entries().await.len(), 1, "on {engine}: {:?}", board.entries().await);
        assert_eq!(board.recorded(&job).await, ["table:Entry.add", "table:Shelf.get"], "on {engine}: the block that was kept is recorded whole");
        board.database.finish().await;
    }
}

/// A read the job finished is answered from its record when it runs
/// again, as a tool's answer is: the retried job follows the path its
/// first attempt took. A read it had not reached is made then.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_read_the_job_finished_is_answered_as_it_was() {
    let board = Board::sqlite(READ).await;
    board.database.execute(SEEDED_SHELF).await;
    let job = Job::new();
    let renamed = board.database.execute("UPDATE \"Shelf\" SET \"title\" = 'Novels', \"revision\" = 2 WHERE \"shelf\" = 1;");
    let answer = board.fails_then_runs_again(&job, renamed).await;
    assert_eq!(answer, "Reading then Novels", "the first read as the first attempt saw it, the second as the table is now");
    let journaled = job.journaled();
    assert_eq!(journaled.iter().filter(|label| label.starts_with("call/table:Shelf.get/")).count(), 2, "{journaled:?}");
}

/// The record of a write is a row of the table's own database, written in
/// the write's transaction, and the queue's journal holds no write.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_writes_record_is_kept_in_the_tables_database() {
    let board = Board::sqlite(ADD).await;
    let job = Job::new();
    board.fails_then_runs_again(&job, async {}).await;
    assert_eq!(board.recorded(&job).await, ["table:Entry.add"]);
    let journaled = job.journaled();
    assert!(journaled.iter().all(|label| !label.contains("table:")), "the journal holds no table write: {journaled:?}");
}

/// A write whose record cannot be written is not made: the two are one
/// transaction, so a job stopped between them leaves neither. Here the
/// record's table refuses every row; the job fails, no entry is stored,
/// and once the table takes rows again the job adds its entry once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_whose_record_cannot_be_written_is_not_made() {
    for main in [ADD, IN_A_BLOCK] {
        let board = Board::sqlite(main).await;
        board
            .database
            .execute(&format!(
                "CREATE TABLE \"{RECORDS}\" (\"job\" TEXT NOT NULL, \"label\" TEXT NOT NULL, \"outcome\" TEXT NOT NULL, PRIMARY KEY (\"job\", \"label\"));\
                 CREATE TRIGGER refuse_records BEFORE INSERT ON \"{RECORDS}\" BEGIN SELECT RAISE(ABORT, 'no record today'); END;"
            ))
            .await;
        let job = Job::new();
        let attempts = Arc::new(AtomicUsize::new(1));
        let refused = run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await;
        let error = refused.expect_err("the write is refused").to_string();
        assert!(error.contains("no record today"), "{error}");
        assert!(error.contains("`corvid_job_writes`") && error.contains("nothing was kept of the job's operation on `Entry`"), "{error}");
        assert_eq!(board.entries().await, Vec::<String>::new(), "no entry without its record");

        board.database.execute("DROP TRIGGER refuse_records;").await;
        text(run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await.expect("the job runs"));
        text(run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await.expect("and again"));
        let rows = if main == ADD { 1 } else { 2 };
        assert_eq!(board.entries().await.len(), rows, "each entry once: {:?}", board.entries().await);
    }
}

/// A journal an earlier release wrote holds the job's tool calls and none
/// of its table operations. The job resumes on it: the tool call it holds
/// is answered from it, the row is added once, and a later run adds none.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_journal_written_before_table_operations_were_recorded_still_resumes() {
    let main = "agent main() -> String:\n    step = answer()\n    entry = Entry.add(\"milk\")\n    return step.to_string() + \" entry \" + entry.id.to_string()\n";
    let board = Board::sqlite(main).await;
    let job = Job::new();
    let call = json!({ "kind": "tool", "identity": { "tool": "answer", "args": [] } });
    let label = format!("call/tool/{}/1", corvid_models::sha256_hex(call.to_string().as_bytes()));
    job.queue.record_checkpoint(&job.id, JobCheckpointKind::CallResult, label, json!({ "result": 41 }), None).unwrap();

    // `answer` would fail if it were called.
    let attempts = Arc::new(AtomicUsize::new(0));
    let runtime = || job.bind(with_answer(Runtime::builder(), &attempts).build());
    let resumed = text(run_ir_with_runtime(&board.ir, None, vec![], &runtime()).await.expect("the job resumes"));
    assert_eq!(resumed, "41 entry 1");
    let again = text(run_ir_with_runtime(&board.ir, None, vec![], &runtime()).await.expect("runs again"));
    assert_eq!(again, "41 entry 1");
    assert_eq!(board.entries().await, ["1 milk 1"]);
    assert_eq!(attempts.load(Ordering::SeqCst), 0, "the tool the journal held was not called");
}

/// Outside a durable job nothing is recorded, and each run writes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn outside_a_job_each_run_writes() {
    let board = Board::sqlite(ADD).await;
    let answered = Arc::new(AtomicUsize::new(1));
    for _ in 0..2 {
        run_ir_with_runtime(&board.ir, None, vec![], &with_answer(Runtime::builder(), &answered).build()).await.expect("runs");
    }
    assert_eq!(board.entries().await, ["1 milk 1", "2 milk 1"]);
    assert!(board.rows(&format!("SELECT name FROM sqlite_master WHERE name = '{RECORDS}'")).await.is_empty(), "and no record is kept");
}

/// The built program of a board, linked with the test tools, whose
/// `answer` fails unless `CORVID_TEST_TOOL_ANSWER` is set.
fn built(board: &Board) -> PathBuf {
    corvid_driver::native_ability_with_tools(&board.ir, true).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let tools = corvid_test_paths::linked_test_tools_staticlib();
    corvid_driver::build_or_get_cached_native(&board.path, &board.source, &board.ir, Some(&tools)).expect("native build").path
}

fn run_built(binary: &Path, board: &Board, queue: &Path, job: &Job, answer: Option<&str>) -> std::process::Command {
    let mut command = std::process::Command::new(binary);
    command
        .current_dir(board.dir.path())
        .env("CORVID_JOB_QUEUE", queue)
        .env("CORVID_JOB_ID", &job.id)
        .env_remove("CORVID_TEST_TOOL_ANSWER")
        .env_remove("CORVID_JOB_OUTCOME")
        .env_remove("CORVID_TRACE_PATH")
        .env_remove("CORVID_REPLAY_TRACE_PATH");
    if let Some(answer) = answer {
        command.env("CORVID_TEST_TOOL_ANSWER", answer);
    }
    command
}

/// A built program's job fails after its write and runs again: one row,
/// and the answer one run gives. Then each engine finishes a job the other
/// began: the record either of them left answers the other.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_built_program_and_the_interpreter_write_a_retried_jobs_row_once() {
    // The built program fails, then the built program runs again.
    let board = Board::sqlite(ADD).await;
    let binary = built(&board);
    let queue = board.dir.path().join("queue.db");
    let job = Job::at(&queue);
    let failed = run_built(&binary, &board, &queue, &job, None).output().expect("runs");
    assert!(!failed.status.success(), "the first attempt fails at `answer`");
    assert_eq!(board.entries().await, ["1 milk 1"], "having added its entry");
    let finished = run_built(&binary, &board, &queue, &job, Some("7")).output().expect("runs");
    assert!(finished.status.success(), "stderr={}", String::from_utf8_lossy(&finished.stderr));
    assert_eq!(String::from_utf8_lossy(&finished.stdout).trim(), "entry 1 r1");
    assert_eq!(board.entries().await, ["1 milk 1"], "a built program's retried job adds its entry once");
    assert_eq!(board.recorded(&job).await, ["table:Entry.add"]);

    // The built program fails, then the interpreter finishes the job.
    let board = Board::sqlite(ADD).await;
    let binary = built(&board);
    let queue = board.dir.path().join("queue.db");
    let job = Job::at(&queue);
    let failed = run_built(&binary, &board, &queue, &job, None).output().expect("runs");
    assert!(!failed.status.success(), "the first attempt fails at `answer`");
    let answered = Arc::new(AtomicUsize::new(1));
    let finished = text(run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &answered).build())).await.expect("the interpreter finishes"));
    assert_eq!(finished, "entry 1 r1");
    assert_eq!(board.entries().await, ["1 milk 1"], "the interpreter was answered the built program's record");

    // The interpreter fails, then the built program finishes the job.
    let board = Board::sqlite(ADD).await;
    let binary = built(&board);
    let queue = board.dir.path().join("queue.db");
    let job = Job::at(&queue);
    let attempts = Arc::new(AtomicUsize::new(0));
    run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await.expect_err("the first attempt fails at `answer`");
    let finished = run_built(&binary, &board, &queue, &job, Some("7")).output().expect("runs");
    assert!(finished.status.success(), "stderr={}", String::from_utf8_lossy(&finished.stderr));
    assert_eq!(String::from_utf8_lossy(&finished.stdout).trim(), "entry 1 r1");
    assert_eq!(board.entries().await, ["1 milk 1"], "the built program was answered the interpreter's record");
}

/// Each kind of write in a built program: the job fails after its write
/// and the built program runs it again, answering what one run answers and
/// leaving the tables as one run leaves them, with each write recorded once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_kind_of_write_in_a_built_program_is_made_once() {
    let mut wrong = Vec::new();
    // Each kind, and how many writes one run makes: each is recorded once.
    for (kind, main, seed, expected, writes) in [
        ("insert", INSERT, "", "inserted r1", 1),
        ("save", SAVE, SEEDED_SHELF, "saved Reading! r2", 1),
        ("delete", DELETE, SEEDED_SHELF, "deleted Reading", 1),
        ("two adds in an atomic block", IN_A_BLOCK, "", "1,2", 2),
        ("a read and a write in an atomic block", READS_ITS_WRITE_IN_A_BLOCK, SEEDED_SHELF, "Reading | saved Reading! r2 | Reading!", 1),
    ] {
        let board = Board::sqlite(main).await;
        if !seed.is_empty() {
            board.database.execute(seed).await;
        }
        let binary = built(&board);
        let queue = board.dir.path().join("queue.db");
        let job = Job::at(&queue);
        let failed = run_built(&binary, &board, &queue, &job, None).output().expect("runs");
        assert!(!failed.status.success(), "{kind}: the first attempt fails at `answer`");
        let finished = run_built(&binary, &board, &queue, &job, Some("7")).output().expect("runs");
        assert!(finished.status.success(), "{kind}: stderr={}", String::from_utf8_lossy(&finished.stderr));
        let left = (String::from_utf8_lossy(&finished.stdout).trim().to_string(), board.entries().await, board.shelves().await);
        let one_run = board.one_run(main, seed).await;
        assert_eq!(one_run.0, expected, "{kind}: what one run answers");
        if left != one_run {
            wrong.push(format!("{kind}: the built program's retried job left {left:?}, one run leaves {one_run:?}"));
        }
        let recorded = board.recorded(&job).await;
        let recorded_writes = recorded.iter().filter(|label| [".add", ".insert", ".save", ".delete"].iter().any(|write| label.ends_with(write))).count();
        if recorded_writes != writes {
            wrong.push(format!("{kind}: the job's record holds {recorded:?}, {writes} write(s) expected"));
        }
        board.database.finish().await;
    }
    assert!(wrong.is_empty(), "a built program's retried job answers and leaves what one run does:\n{}", wrong.join("\n"));
}

/// A built program killed after its write, as a job's runner is killed
/// with its worker: the interpreter runs the job again and adds no row.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_built_program_killed_after_its_write_leaves_a_row_the_retry_does_not_add_again() {
    let main = "tool slow_answer(ms: Int) -> Int\n\nagent main() -> String:\n    entry = Entry.add(\"milk\")\n    waited = slow_answer(60000)\n    return \"entry \" + entry.id.to_string()\n";
    let board = Board::sqlite(main).await;
    let binary = built(&board);
    let queue = board.dir.path().join("queue.db");
    let job = Job::at(&queue);
    // The built program adds its entry, then waits a minute.
    let mut running = run_built(&binary, &board, &queue, &job, None).spawn().expect("starts");
    let started = std::time::Instant::now();
    while board.entries().await.is_empty() {
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "the built program never added its entry");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    running.kill().expect("killed");
    running.wait().expect("gone");

    let runtime = Runtime::builder().tool("slow_answer", |_args| async move { Ok(json!(0)) }).build();
    let finished = text(run_ir_with_runtime(&board.ir, None, vec![], &job.bind(runtime)).await.expect("the job runs again"));
    assert_eq!(finished, "entry 1");
    assert_eq!(board.entries().await, ["1 milk 1"]);
}

/// Two queues, each with a first job that writes the same row: both rows
/// are written. A queue numbers its jobs from one, and the second queue's
/// `job_1` once found the first one's record and wrote nothing, as after a
/// queue's file was made again beside a database that was kept.
#[tokio::test]
async fn the_first_job_of_another_queue_makes_its_own_write() {
    for database in TestDatabase::every_engine().await {
        let board = Board::on(database, ADD).await;
        for (queue, entry) in [(1, "entry 1 r1"), (2, "entry 2 r1")] {
            let job = Job::new();
            assert_eq!(job.id, "job_1", "each queue numbers its own jobs");
            let attempts = Arc::new(AtomicUsize::new(1));
            let said = run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await.expect("the job runs");
            assert_eq!(said, Value::String(entry.into()), "queue {queue}");
        }
        assert_eq!(board.rows("SELECT id, text FROM \"Entry\" ORDER BY id").await, ["1 milk", "2 milk"]);
    }
}

/// A job stopped after its write by a release that recorded it under the
/// job's number alone, and run again by this one: the row is still written
/// once.
#[tokio::test]
async fn a_job_recorded_by_an_earlier_release_still_writes_once() {
    let board = Board::sqlite(ADD).await;
    let path = board.dir.path().join("queue.sqlite");
    let job = Job::at(&path);
    let attempts = Arc::new(AtomicUsize::new(0));
    let first = run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await;
    assert!(first.is_err(), "the step after the write fails the first time");
    // As the earlier release left both files: no identity, and its record
    // under the number.
    let Job { queue, id } = job;
    drop(queue);
    rusqlite::Connection::open(&path).unwrap().execute_batch("DROP TABLE queue_identity").unwrap();
    let TestDatabase::Sqlite { path: rows, .. } = &board.database else { panic!("a SQLite board") };
    let renamed = rusqlite::Connection::open(rows).unwrap().execute(&format!("UPDATE {RECORDS} SET job = ?1"), [&id]).unwrap();
    assert_eq!(renamed, 1, "one write was recorded");

    let job = Job { queue: Arc::new(DurableQueueRuntime::open(&path).unwrap()), id };
    let said = run_ir_with_runtime(&board.ir, None, vec![], &job.bind(with_answer(Runtime::builder(), &attempts).build())).await.expect("the job resumes");
    assert_eq!(said, Value::String("entry 1 r1".into()));
    assert_eq!(board.rows("SELECT id, text FROM \"Entry\" ORDER BY id").await, ["1 milk"]);
}
