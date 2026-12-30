//! Native code reads a table's row with `get`, and refuses by name what it
//! does not read yet: a table with a column it cannot store, a `grounded`
//! table, or a query's aggregate. The driver and
//! the runtime ask one rule (`corvid_ir::table_not_native`).
//!
//! The read itself runs the same program on the interpreter and as a built
//! binary, each on its own database made by the same migration and filled
//! with the same rows, and compares the answers.

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

fn ability(src: &str) -> Result<(), String> {
    let ir = compile_to_ir(src).unwrap_or_else(|d| panic!("compile: {d:?}"));
    native_ability(&ir).map_err(|reason| reason.to_string())
}

/// A program over one table of `columns`, whose `main` reads row 1.
fn notes(database_extra: &str, columns: &str, main: &str) -> String {
    format!(
        "database notes:\n    engine: sqlite\n    location: \"notes.db\"\n{database_extra}\n\
         table Note in notes:\n    key id: Int numbered\n{columns}\n\
         {main}"
    )
}

const READ: &str = "agent main() -> Int:\n    found = Note.get(1)\n    return match found:\n        Some(n) -> n.id\n        None -> 0\n";

#[test]
fn a_read_of_a_plain_table_runs_natively() {
    let src = notes("", "    text: String\n    done: Bool\n    due: Option<Int>\n", READ);
    assert_eq!(ability(&src), Ok(()));
}

/// A sealed `Secret` column is read and written natively since
/// 2026-12-20; `native_sealed_columns.rs` holds what both engines do with
/// one.
#[test]
fn a_secret_column_runs_natively() {
    // A table with a sealed column cannot number its rows, so its key is
    // given.
    let src = notes(
        "    encryption: key(secret(\"NOTES_KEY\"))\n",
        "    text: String\n    token: Secret\n",
        READ,
    )
    .replace("key id: Int numbered", "key id: Int");
    assert_eq!(ability(&src), Ok(()));
}

#[test]
fn a_grounded_column_is_refused_by_name() {
    let src = notes("", "    text: Grounded<String>\n", READ);
    let refused = ability(&src).unwrap_err();
    assert!(refused.contains("column `text` holds a `Grounded` value"), "{refused}");
}

#[test]
fn a_query_and_its_aggregates_run_natively_and_a_group_whose_key_native_maps_hold_is_native() {
    let count = "agent main() -> Int:\n    return Note.all().count()\n";
    assert_eq!(ability(&notes("", "    text: String\n", count)), Ok(()));
    let rows = "agent main() -> Int:\n    return Note.where(fn (n) -> n.text == \"a\").order_by(fn (n) -> n.text).take(2).length()\n";
    assert_eq!(ability(&notes("", "    text: String\n", rows)), Ok(()));
    let grouped = "agent main() -> Map<String, Int>:\n    return Note.all().count_by(fn (n) -> n.text)\n";
    assert_eq!(ability(&notes("", "    text: String\n", grouped)), Ok(()));
    let by_truth = "agent main() -> Map<Bool, Int>:\n    return Note.all().count_by(fn (n) -> n.done)\n";
    assert_eq!(ability(&notes("", "    text: String\n    done: Bool\n", by_truth)), Ok(()));
    let by_count = "agent main() -> Map<Int, Int>:\n    return Note.all().count_by(fn (n) -> n.copies)\n";
    assert_eq!(ability(&notes("", "    text: String\n    copies: Int\n", by_count)), Ok(()));
}


/// A table of the column kinds a read decodes: text, a boolean, an
/// optional number, a list stored as JSON and an exact decimal.
fn shelf(settings: &str, agents: &str) -> String {
    format!(
        "database library:\n{settings}\n\n\
         table Shelf in library:\n    key shelf: Int\n    title: String\n    open: Bool\n    floor: Option<Int>\n    tags: List<String>\n    price: Decimal\n\n\
         {agents}"
    )
}

/// Puts the rows every read finds. It writes, so it runs on the
/// interpreter only.
const SEED: &str = "agent stored(row: Shelf) -> Int:\n    return match Shelf.insert(row):\n        Ok(kept) -> kept.revision\n        Err(_) -> 0\n\n\
agent main() -> Int:\n    a = stored(Shelf(1, \"Novels\", true, Some(2), [\"fiction\", \"long\"], 19.90))\n    b = stored(Shelf(2, \"Atlases\", false, None, [], 0.05))\n    return a + b\n";

/// Reads two rows that exist and one that does not.
const READ_SHELVES: &str = "agent shown(id: Int) -> String:\n    return match Shelf.get(id):\n        Some(s) -> s.title + \" \" + s.open.to_string() + \" \" + s.tags.length().to_string() + \" \" + s.price.to_string() + \" r\" + s.revision.to_string() + floor(s.floor)\n        None -> \"absent\"\n\n\
agent floor(at: Option<Int>) -> String:\n    return match at:\n        Some(n) -> \" floor \" + n.to_string()\n        None -> \" no floor\"\n\n\
agent main() -> String:\n    return shown(1) + \" | \" + shown(2) + \" | \" + shown(3)\n";

/// One tier's own database, made by the same migration and filled by the
/// same seed, and the program that reads it.
async fn seeded(database: &TestDatabase, dir: &std::path::Path) -> (corvid_ir::IrFile, std::path::PathBuf) {
    let seed = shelf(&database.settings(), SEED);
    // Migrated where the built program starts, as it checks at start.
    database.migrate_tables_in(&seed, dir).await;
    let seed_ir = compile_to_ir(&seed).unwrap_or_else(|d| panic!("seed: {d:#?}"));
    run_ir_with_runtime(&seed_ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("the rows are stored");
    let read = shelf(&database.settings(), READ_SHELVES);
    let path = dir.join("main.cor");
    std::fs::write(&path, &read).expect("write the program");
    let ir = compile_to_ir_with_config_at_path(&read, &path, None).unwrap_or_else(|d| panic!("read: {d:#?}"));
    (ir, path)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_read_with_get_is_the_same_on_the_interpreter_and_built() {
    let expected = "Novels true 2 19.90 r1 floor 2 | Atlases false 0 0.05 r1 no floor | absent";
    for interpreter_db in TestDatabase::every_engine().await {
        let label = interpreter_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, _) = seeded(&interpreter_db, dir.path()).await;
        let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("reads on the interpreter");
        assert_eq!(interpreted, corvid_vm::Value::String(expected.into()), "the interpreter's answer on {label}");
        interpreter_db.finish().await;
    }
    for native_db in TestDatabase::every_engine().await {
        let label = native_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, path) = seeded(&native_db, dir.path()).await;
        native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
        let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
        assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
        let output = std::process::Command::new(built.output_path.expect("a binary"))
            .current_dir(dir.path())
            .env("CORVID_DEBUG_ALLOC", "1")
            .output()
            .expect("runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "on {label}: stderr={stderr}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected, "the built binary's answer on {label}");
        // Every row, text and list the reads made is freed.
        let count = |name: &str| -> i64 {
            stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
        };
        assert_eq!(count("ALLOCS"), count("RELEASES"), "on {label}: {stderr}");
        native_db.finish().await;
    }
}

/// Reads a table whose database was never migrated, so the read fails with
/// a database outage: a `try` around an agent that reads, a `try` around
/// the read itself, and a `try` around an agent that writes, each give
/// their fallback.
const READ_UNDER_TRY: &str = "agent shown(id: Int) -> String:\n    return match Shelf.get(id):\n        Some(s) -> s.title\n        None -> \"absent\"\n\n\
agent direct(id: Int) -> String:\n    found = try Shelf.get(id) else None\n    return match found:\n        Some(s) -> s.title\n        None -> \"nothing read\"\n\n\
agent put() -> String:\n    return match Shelf.insert(Shelf(9, \"Maps\", true, None, [], 1.00)):\n        Ok(kept) -> kept.title\n        Err(_) -> \"conflict\"\n\n\
agent main() -> String:\n    return (try shown(1) else \"the shelf could not be read\") + \" | \" + direct(2) + \" | \" + (try put() else \"the shelf could not be written\")\n";

/// The program built as `corvid run --target native` builds it, with no
/// check of its tables at start, since `corvid run` has asked already: the
/// failing database stands for one that fails after the program started,
/// which a program `corvid build` makes refuses to start on
/// (`a_built_program_checks_its_tables_before_it_starts`).
fn built_without_the_start_check(ir: &corvid_ir::IrFile, path: &std::path::Path) -> std::path::PathBuf {
    corvid_codegen_cl::build_native_to_disk_with(ir, "main", &path.with_file_name("main"), &[], corvid_codegen_cl::BuiltFor::default()).expect("builds")
}

/// A database that fails is an outage a `try` catches, on the interpreter
/// and in a built binary alike, and the binary frees what it made.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_try_catches_a_failing_read_on_the_interpreter_and_built() {
    let expected = "the shelf could not be read | nothing read | the shelf could not be written";
    let program = |database: &TestDatabase| shelf(&database.settings(), READ_UNDER_TRY);
    for interpreter_db in TestDatabase::every_engine().await {
        let label = interpreter_db.label();
        let ir = compile_to_ir(&program(&interpreter_db)).unwrap_or_else(|d| panic!("{d:#?}"));
        let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("caught on the interpreter");
        assert_eq!(interpreted, corvid_vm::Value::String(expected.into()), "the interpreter's answer on {label}");
        interpreter_db.finish().await;
    }
    for native_db in TestDatabase::every_engine().await {
        let label = native_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let source = program(&native_db);
        let path = dir.path().join("main.cor");
        std::fs::write(&path, &source).expect("write the program");
        let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
        let output = std::process::Command::new(built_without_the_start_check(&ir, &path)).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "on {label}: stderr={stderr}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected, "the built binary's answer on {label}");
        let count = |name: &str| -> i64 {
            stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
        };
        assert_eq!(count("ALLOCS"), count("RELEASES"), "on {label}: {stderr}");
        native_db.finish().await;
    }
}
