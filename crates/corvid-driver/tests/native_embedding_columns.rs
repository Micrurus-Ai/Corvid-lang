//! A built program stores and reads `Embedding<m>` columns as the
//! interpreter does: `insert` writes the vector with its model's identity,
//! `get` and a query read it back, and an absent optional vector stays
//! absent. Each program runs on the interpreter and as a built binary, each
//! on its own database made by the same migration, on SQLite and, when
//! `CORVID_TEST_POSTGRES_URL` is set, on PostgreSQL, and the answers are
//! compared, between the two runs and between the engines. The stored bytes are one format, so a database the interpreter
//! wrote is read by the built binary. The model is a tiny local one written
//! in the test, so no provider is called.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_models::testing::TinySentenceEncoder;
use corvid_vm::Value;
use std::path::{Path, PathBuf};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

fn program(settings: &str, main: &str) -> String {
    format!(
        "import model \"models/minilm\" as minilm effects: local_inference\n\n\
         effect local_inference:\n    cost: $0.001\n\n\
         database notes:\n{settings}\n\n\
         table Passage:\n    key id: String\n    text: String\n    meaning: Embedding<minilm>\n    summary: Option<Embedding<minilm>>\n\n\
         agent remember(id: String, text: String, summarized: Bool) -> String:\n    summary = None\n    if summarized:\n        summary = Some(minilm.embed(\"short \" + text))\n    \
         return match Passage.insert(Passage(id, text, minilm.embed(text), summary)):\n        Ok(p) -> p.id + \" r\" + p.revision.to_string()\n        Err(_) -> \"taken\"\n\n\
         agent numbers(v: Embedding<minilm>) -> String:\n    return v.values().to_json()\n\n\
         agent shown(p: Passage) -> String:\n    summary = match p.summary:\n        Some(v) -> numbers(v)\n        None -> \"none\"\n    \
         return p.id + \" \" + p.meaning.values().to_json() + \" \" + summary + \" \" + (p.meaning == minilm.embed(p.text)).to_string()\n\n\
         agent closest(question: String, topic: String) -> String:\n    out = \"\"\n    for r in Passage.where(fn (p) -> p.id != topic).nearest(fn (p) -> p.summary, minilm.embed(question)).take(2):\n        out = out + r.item.id + \" \" + r.score.to_string() + \" \"\n    out = out + \"/ \"\n    for r in Passage.nearest(fn (p) -> p.meaning, minilm.embed(question)).take(3):\n        out = out + r.item.id + \" \" + r.score.to_string() + \" \"\n    return out\n\n\
         agent read() -> String:\n    got = match Passage.get(\"river\"):\n        Some(p) -> shown(p)\n        None -> \"no river\"\n    out = got\n    \
         for p in Passage.where(fn (p) -> p.id != \"sea\"):\n        out = out + \" | \" + shown(p)\n    return out\n\n\
         {main}"
    )
}

const WRITE_THEN_READ: &str = "agent main() -> String:\n    a = remember(\"river\", \"the river runs north\", true)\n    b = remember(\"sea\", \"the sea\", false)\n    c = remember(\"road\", \"the road climbs into the hills\", false)\n    again = remember(\"river\", \"another river\", false)\n    return a + \", \" + b + \", \" + c + \", \" + again + \" :: \" + read()\n";

const SEARCH: &str = "agent main() -> String:\n    a = remember(\"river\", \"the river runs north\", true)\n    b = remember(\"sea\", \"the sea\", true)\n    c = remember(\"road\", \"the road climbs into the hills\", false)\n    return closest(\"river\", \"sea\") + \"| \" + closest(\"sea\", \"none\")\n";

const WRITE: &str = "agent main() -> String:\n    a = remember(\"river\", \"the river runs north\", true)\n    c = remember(\"road\", \"the road climbs into the hills\", false)\n    return a + \", \" + c\n";

const READ: &str = "agent main() -> String:\n    return read()\n";

fn project(dir: &Path, source: &str) -> PathBuf {
    TinySentenceEncoder::default().write(&dir.join("models/minilm"));
    let path = dir.join("main.cor");
    std::fs::write(&path, source).unwrap();
    path
}

/// `database`'s tables, made by the migration of the program `main`
/// belongs to, checked beside its model folder.
async fn migrate(database: &TestDatabase, main: &str) {
    let source = program(&database.settings(), main);
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path(), &source);
    database.create_tables_at(&source, &path).await;
}

/// `main` on the interpreter, against `database`.
async fn interpreted(database: &TestDatabase, main: &str) -> Result<String, String> {
    let source = program(&database.settings(), main);
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path(), &source);
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    run_ir_with_runtime(&ir, Some("main"), vec![], &corvid_runtime::Runtime::builder().build())
        .await
        .map(|value| match value {
            Value::String(text) => text.to_string(),
            other => panic!("main answers text, not {other:?}"),
        })
        .map_err(|error| error.to_string())
}

/// `main` built and run against `database`: whether it succeeded, what it
/// printed and what it said on stderr.
fn built(database: &TestDatabase, main: &str) -> (bool, String, String) {
    let source = program(&database.settings(), main);
    let dir = tempfile::tempdir().unwrap();
    let path = project(dir.path(), &source);
    // Started beside the migration that made `database`'s tables, as a
    // built program checks its tables at start.
    database.write_migration_beside(&source, &path);
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).current_dir(dir.path()).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success(), stdout, String::from_utf8_lossy(&output.stderr).to_string())
}

fn count(stderr: &str, name: &str) -> i64 {
    stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
}

/// Two databases on each engine available here: one for the interpreter,
/// one for the built binary, each made by the same migration.
async fn two_on_each_engine() -> Vec<(TestDatabase, TestDatabase)> {
    TestDatabase::every_engine().await.into_iter().zip(TestDatabase::every_engine().await).collect()
}

/// `main` on the interpreter and built, each against its own database on
/// each engine: the interpreter's answer, and the built binary's run, per
/// engine, in the order `every_engine` gives them.
async fn on_both(main: &str) -> Vec<(String, String, (bool, String, String))> {
    let mut answers = Vec::new();
    for (for_interpreter, for_built) in two_on_each_engine().await {
        let label = for_interpreter.label().to_string();
        migrate(&for_interpreter, main).await;
        let interpreted = interpreted(&for_interpreter, main).await.unwrap_or_else(|e| panic!("the interpreter runs it on {label}: {e}"));
        for_interpreter.finish().await;
        migrate(&for_built, main).await;
        let built = built(&for_built, main);
        for_built.finish().await;
        answers.push((label, interpreted, built));
    }
    answers
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_embedding_column_is_stored_and_read_the_same_on_the_interpreter_and_built() {
    let answers = on_both(WRITE_THEN_READ).await;
    for (label, on_interpreter, (succeeded, printed, stderr)) in &answers {
        assert!(succeeded, "on {label}: stderr={stderr}");
        assert_eq!(printed, on_interpreter, "the built binary's answer on {label}");
        assert!(on_interpreter.starts_with("river r1, sea r1, road r1, taken :: river ["), "on {label}: {on_interpreter}");
        // The vector read back equals a fresh embedding of the same text, and
        // the absent summary stays absent.
        assert!(on_interpreter.contains(" none true"), "on {label}: {on_interpreter}");
        assert!(!on_interpreter.contains("| sea"), "the query's condition holds on {label}: {on_interpreter}");
        assert_eq!(count(stderr, "ALLOCS"), count(stderr, "RELEASES"), "every vector and row is freed on {label}: {stderr}");
    }
    // A vector is stored and read back exactly on every engine.
    assert!(answers.iter().all(|(_, answer, _)| *answer == answers[0].1), "every engine answers alike: {answers:#?}");
}

/// `nearest` ranks alike on both engines, through the runtime's one
/// ranking: the same rows in the same order with the same scores, with a
/// condition and `take`, and a row whose optional vector is absent is not
/// a candidate.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_nearest_search_ranks_the_same_on_the_interpreter_and_built() {
    let answers = on_both(SEARCH).await;
    for (label, on_interpreter, (succeeded, printed, stderr)) in &answers {
        assert!(succeeded, "on {label}: stderr={stderr}");
        assert_eq!(printed, on_interpreter.trim(), "the built binary's ranking on {label}");
        // By summary, without the sea and the road (no summary): the river.
        let by_summary = on_interpreter.split("/ ").next().unwrap();
        assert_eq!(by_summary.split_whitespace().next(), Some("river"), "on {label}: {on_interpreter}");
        assert!(!by_summary.contains("road") && !by_summary.contains("sea"), "the condition holds, and a row with no vector is not a candidate, on {label}: {on_interpreter}");
        assert_eq!(count(stderr, "ALLOCS"), count(stderr, "RELEASES"), "every ranked row is freed on {label}: {stderr}");
    }
    assert!(answers.iter().all(|(_, answer, _)| *answer == answers[0].1), "every engine ranks alike: {answers:#?}");
}

/// One stored format: rows the interpreter wrote are read by the built
/// binary, and the other way round, with the same answer, on each engine.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_database_one_engine_wrote_is_read_by_the_other() {
    for (database, other) in two_on_each_engine().await {
        let label = database.label().to_string();
        migrate(&database, WRITE).await;
        interpreted(&database, WRITE).await.expect("the interpreter writes");
        let (succeeded, built_read, stderr) = built(&database, READ);
        assert!(succeeded, "on {label}: stderr={stderr}");
        let interpreter_read = interpreted(&database, READ).await.expect("the interpreter reads");
        assert_eq!(built_read, interpreter_read, "the built binary reads the interpreter's rows on {label}");
        database.finish().await;

        migrate(&other, WRITE).await;
        let (succeeded, _, stderr) = built(&other, WRITE);
        assert!(succeeded, "on {label}: stderr={stderr}");
        let read_back = interpreted(&other, READ).await.expect("the interpreter reads the built binary's rows");
        other.finish().await;
        assert_eq!(read_back, interpreter_read, "the interpreter reads the built binary's rows the same on {label}");
    }
}
