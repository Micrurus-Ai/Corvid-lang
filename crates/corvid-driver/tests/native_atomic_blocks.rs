//! An `atomic:` block runs in a built program as on the interpreter: its
//! writes commit together when it reaches its end, a `?` that leaves it
//! undoes them, and a failure inside it keeps nothing. The block's begin,
//! commit and rollback are the same
//! calls in both tiers' traces. Each program runs on the interpreter and
//! as a built binary, each on its own new SQLite database, and the answers
//! are compared.
//!
//! `add_planned` is the starter board's (`corvid new board`), as written.

use std::path::Path;

use corvid_driver::{compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

fn program(settings: &str, main: &str) -> String {
    format!(
        "database projects:\n{settings}\n\n\
choice Column:\n    Planned\n    InProgress\n    Done\n\n\
choice Label:\n    Feature\n    Fix\n    Chore\n    Research\n\n\
table Card:\n    key id: Int numbered\n    title: String where len_between(1, 80) and not_blank\n    label: Label\n    points: Int where between(1, 13)\n    owner: String\n    column: Column\n    position: Int where between(0, 500)\n\n\
table Ledger:\n    key entry: Int\n    note: String\n\n\
type NewCard:\n    title: String where len_between(1, 80) and not_blank\n    label: Label\n    points: Int where between(1, 13)\n\n\
agent add_planned(tasks: List<NewCard>) -> List<Card>:\n    added: List<Card> = []\n    atomic:\n        for task in tasks:\n            added.append(Card.add(task.title, task.label, task.points, \"\", Planned, 0))\n    return added\n\n\
agent logged(first: Int, second: Int) -> Result<Ledger, Conflict<Ledger>>:\n    atomic:\n        kept = Ledger.insert(Ledger(first, \"kept\"))?\n        last = Ledger.insert(Ledger(second, \"kept\"))?\n    return Ok(last)\n\n\
agent described(outcome: Result<Ledger, Conflict<Ledger>>) -> String:\n    return match outcome:\n        Ok(last) -> \"kept to \" + last.entry.to_string()\n        Err(_) -> \"conflict, nothing kept\"\n\n\
agent failing(zero: Int) -> Int:\n    atomic:\n        kept = Ledger.insert(Ledger(9, \"lost\"))\n        broken = 10 / zero\n    return broken\n\n\
agent present(entry: Int) -> String:\n    return match Ledger.get(entry):\n        Some(_) -> \"y\"\n        None -> \"n\"\n\n\
agent card_named(id: Int) -> String:\n    return match Card.get(id):\n        Some(card) -> card.title\n        None -> \"none\"\n\n\
{main}"
    )
}

const EVERY_ENDING: &str = "agent main() -> String:\n    added = add_planned([NewCard(\"Design\", Feature, 3), NewCard(\"Build\", Fix, 5)])\n    ids = \"\"\n    for card in added:\n        ids = ids + card.id.to_string() + \":\" + card.title + \",\"\n    first = described(logged(1, 2))\n    second = described(logged(3, 1))\n    return ids + \" | \" + first + \" | \" + second + \" | \" + present(1) + present(2) + present(3) + \" | \" + card_named(1) + \" \" + card_named(2) + \" \" + card_named(3)\n";

const FAILING: &str = "agent main() -> String:\n    return failing(0).to_string()\n";

/// What one tier did: its answer or its error, and the trace's table calls.
struct Ran {
    answer: Result<String, String>,
    table_calls: Vec<String>,
    /// How many `Ledger` rows the database holds after the run.
    kept: i64,
}

fn ledger_rows(database: &TestDatabase) -> i64 {
    let TestDatabase::Sqlite { path, .. } = database else { panic!("these tests run on SQLite") };
    rusqlite::Connection::open(path).expect("open").query_row("SELECT COUNT(*) FROM \"Ledger\"", [], |row| row.get(0)).expect("count")
}

/// The names of the table calls a trace records, in order: each event's
/// text naming a `table:` call.
fn table_calls(trace: &Path) -> Vec<String> {
    let mut calls = Vec::new();
    for line in std::fs::read_to_string(trace).unwrap_or_default().lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let Some(fields) = event.as_object() else { continue };
        let kind = fields.get("kind").and_then(|kind| kind.as_str()).unwrap_or_default();
        for value in fields.values() {
            if let Some(name) = value.as_str().filter(|text| text.starts_with("table:")) {
                calls.push(format!("{kind} {name}"));
            }
        }
    }
    calls
}

async fn interpreted(main: &str) -> Ran {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings(), main);
    database.create_tables(&source).await;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write");
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let traces = tempfile::tempdir().expect("trace dir");
    let runtime = Runtime::builder().trace_to(traces.path()).build();
    let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime)
        .await
        .map(|value| match value {
            corvid_vm::Value::String(text) => text.to_string(),
            other => panic!("main answers text, not {other:?}"),
        })
        .map_err(|error| error.to_string());
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let kept = ledger_rows(&database);
    database.finish().await;
    Ran { answer, table_calls: table_calls(&trace), kept }
}

/// The built binary's run, with whether it succeeded, what it printed or
/// said on stderr, and its allocation counts.
async fn built(main: &str) -> (Ran, String) {
    let database = TestDatabase::sqlite();
    let source = program(&database.settings(), main);
    // Migrated where it starts, as a built program checks at start.
    let dir = tempfile::tempdir().expect("tempdir");
    database.migrate_tables_in(&source, dir.path()).await;
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write");
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let trace = dir.path().join("native.jsonl");
    let output = std::process::Command::new(built.output_path.expect("a binary"))
        .current_dir(dir.path())
        .env("CORVID_DEBUG_ALLOC", "1")
        .env("CORVID_TRACE_PATH", &trace)
        .env_remove("CORVID_REPLAY_TRACE_PATH")
        .output()
        .expect("runs");
    let kept = ledger_rows(&database);
    database.finish().await;
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let answer = if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(stderr.clone())
    };
    (Ran { answer, table_calls: table_calls(&trace), kept }, stderr)
}

fn count(stderr: &str, name: &str) -> i64 {
    stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
}

/// The board's `add_planned` commits every card; a `?` that leaves a block
/// undoes the write before it; and the trace records each block's begin
/// and its commit or rollback in the same order on both tiers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_atomic_block_commits_or_rolls_back_alike_on_both() {
    let expected = "1:Design,2:Build, | kept to 2 | conflict, nothing kept | yyn | Design Build none";
    let interpreter = interpreted(EVERY_ENDING).await;
    assert_eq!(interpreter.answer.as_deref(), Ok(expected), "the interpreter's answer");
    let (binary, stderr) = built(EVERY_ENDING).await;
    assert_eq!(binary.answer.as_deref(), Ok(expected), "the built binary's answer");
    assert_eq!(count(&stderr, "ALLOCS"), count(&stderr, "RELEASES"), "{stderr}");
    let blocks = |calls: &[String]| -> Vec<String> {
        calls.iter().filter(|call| call.ends_with(".begin") || call.ends_with(".commit") || call.ends_with(".rollback")).cloned().collect()
    };
    let ended = blocks(&interpreter.table_calls);
    assert!(ended.iter().any(|call| call.ends_with("table:projects.rollback")), "the interpreter rolled a block back: {ended:?}");
    assert_eq!(blocks(&binary.table_calls), ended, "each block's begin and ending, in order");
    assert_eq!(binary.table_calls, interpreter.table_calls, "every table call, in order");
}

/// A failure inside a block stops the run on both tiers, and the block's
/// write before it is not kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_inside_a_block_keeps_nothing_on_both() {
    let interpreter = interpreted(FAILING).await;
    assert!(interpreter.answer.is_err(), "the interpreter stops the run");
    assert_eq!(interpreter.kept, 0, "the interpreter kept the block's write");
    let (binary, _) = built(FAILING).await;
    assert!(binary.answer.is_err(), "the built binary stops the run: {:?}", binary.answer);
    assert_eq!(binary.kept, 0, "the built binary kept the block's write");
}
