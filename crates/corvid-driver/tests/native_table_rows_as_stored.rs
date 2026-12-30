//! A built program reads rows as they are stored, as the interpreter does:
//! a row whose stored value breaks its field's rule (written before the
//! rule was tightened, or with plain SQL) fails the read with the rule's
//! words on both, and a table keyed by several columns is read with `get`
//! on all of them. Each side runs the same program on its own database,
//! made by the same migration and filled by the same rows.

use std::path::{Path, PathBuf};
use std::process::Command;

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// What one tier answered: the value, or the failure's words.
fn interpreted(answer: Result<corvid_vm::Value, corvid_driver::RunError>) -> Result<String, String> {
    match answer {
        Ok(corvid_vm::Value::String(text)) => Ok(text.to_string()),
        Ok(other) => panic!("a String, got a {}", other.type_name()),
        Err(error) => Err(error.to_string()),
    }
}

/// Build the program at `path` and run it: its answer on stdout, or what
/// it said on stderr when it failed. Every allocation it made is freed
/// when it succeeds.
///
/// It starts in its program's folder, beside the migration that made
/// `database`'s tables, as a built program checks its tables at start.
fn built(database: &TestDatabase, path: &Path) -> Result<String, String> {
    corvid_test_paths::linked_test_tools_staticlib();
    let dir = path.parent().expect("the program's folder");
    database.write_migration_in(&std::fs::read_to_string(path).expect("the program"), dir);
    let build = corvid_driver::build_native_to_disk(path, &[]).expect("builds");
    assert!(build.diagnostics.is_empty(), "{:#?}", build.diagnostics);
    let output = Command::new(build.output_path.expect("a binary")).current_dir(dir).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(stderr);
    }
    let count = |name: &str| -> i64 {
        stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
    };
    assert_eq!(count("ALLOCS"), count("RELEASES"), "{stderr}");
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Write `source` beside a new database and compile it as `corvid build`
/// would.
fn program_at(dir: &Path, source: &str) -> (corvid_ir::IrFile, PathBuf) {
    let path = dir.join("main.cor");
    std::fs::write(&path, source).expect("write the program");
    let ir = compile_to_ir_with_config_at_path(source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    (ir, path)
}

fn books(settings: &str, agents: &str) -> String {
    format!("database library:\n{settings}\n\ntable Book in library:\n    key id: Int\n    title: String\n    copies: Int where between(0, 1000)\n\n{agents}")
}

const SEED_BOOKS: &str = "agent stored(row: Book) -> Int:\n    return match Book.insert(row):\n        Ok(kept) -> kept.revision\n        Err(_) -> 0\n\n\
agent main() -> Int:\n    return stored(Book(1, \"Emma\", 3)) + stored(Book(2, \"Dune\", 40))\n";

/// Stores two rows through the program, then gives the second a value its
/// rule refuses, with plain SQL, as a row written before the rule was
/// tightened holds it.
///
/// The tables are made for `agents`, the program that reads them, with the
/// indexes its queries need, as its migration makes them.
async fn seeded_books(database: &TestDatabase, agents: &str) {
    let seed = books(&database.settings(), SEED_BOOKS);
    database.create_tables(&books(&database.settings(), agents)).await;
    let ir = compile_to_ir(&seed).unwrap_or_else(|d| panic!("seed: {d:#?}"));
    run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("the rows are stored");
    database.execute("UPDATE Book SET copies = 5000 WHERE id = 2").await;
}

const READ_BOOKS: [(&str, &str); 4] = [
    ("a row that keeps its rule", "agent main() -> String:\n    return match Book.get(1):\n        Some(b) -> b.title + \" \" + b.copies.to_string()\n        None -> \"absent\"\n"),
    ("a row that breaks its rule, read with get", "agent main() -> String:\n    return match Book.get(2):\n        Some(b) -> b.title + \" \" + b.copies.to_string()\n        None -> \"absent\"\n"),
    ("a row that breaks its rule, read by a query", "agent main() -> String:\n    out = \"\"\n    for b in Book.where(fn (b) -> b.copies > 0):\n        out = out + b.title + \",\"\n    return out\n"),
    ("a row that breaks its rule, read under try", "agent main() -> String:\n    found = try Book.get(2) else None\n    return match found:\n        Some(b) -> b.title\n        None -> \"caught\"\n"),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_value_that_breaks_its_rule_fails_the_read_both_ways() {
    for (case, agents) in READ_BOOKS {
        let interpreter_db = TestDatabase::sqlite();
        seeded_books(&interpreter_db, agents).await;
        let source = books(&interpreter_db.settings(), agents);
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, _) = program_at(dir.path(), &source);
        let on_interpreter = interpreted(run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await);
        interpreter_db.finish().await;

        let native_db = TestDatabase::sqlite();
        seeded_books(&native_db, agents).await;
        let source = books(&native_db.settings(), agents);
        let dir = tempfile::tempdir().expect("tempdir");
        let (_, path) = program_at(dir.path(), &source);
        let on_native = built(&native_db, &path);
        native_db.finish().await;

        let broken = "a stored `Book` row breaks `Book.copies` must be between(0, 1000): it holds 5000";
        match &on_interpreter {
            Ok(answer) => {
                assert_eq!(answer, "Emma 3", "{case}");
                assert_eq!(on_native.as_ref(), Ok(answer), "{case}: the built binary's answer is the interpreter's");
            }
            Err(said) => {
                // The interpreter names where; the binary names the failure
                // as every uncaught failure, then its allocation counts.
                let said = said.split_once("] ").map_or(said.as_str(), |(_, said)| said);
                assert_eq!(said, broken, "{case}: the rule's words on the interpreter");
                let native = on_native.as_ref().expect_err(case);
                assert_eq!(native.lines().next(), Some(format!("corvid: {broken}").as_str()), "{case}: the same words in the built binary");
            }
        }
        // A broken row is not an outage: `try` catches a database that
        // fails, never a value that breaks its rule.
        assert_eq!(on_interpreter.is_ok(), case == "a row that keeps its rule", "{case}: {on_interpreter:?}");
    }
}

/// A table whose column holds a calc rule. The row would be written
/// through the program, which runs the rule; reading it back decodes it,
/// and no decoder runs a calc rule yet, so both engines stopped every
/// read alike, for a value the rule accepts.
fn items(settings: &str) -> String {
    format!(
        "calc valid_sku(s: String) -> Bool:\n    return s.starts_with(\"SKU-\")\n\n\
         database shop:\n{settings}\n\n\
         table Item in shop:\n    key id: Int\n    sku: String where valid_sku\n\n\
         agent main() -> String:\n    stored = Item.insert(Item(1, \"SKU-1\"))\n    return match Item.get(1):\n        Some(i) -> i.sku\n        None -> \"absent\"\n"
    )
}

/// Such a program reaches neither engine: the check both share refuses
/// the column, where the two used to stop every read with "which the calc
/// `valid_sku` has not checked here". A build is refused as a run is, with
/// the same words.
#[test]
fn a_column_with_a_calc_rule_is_refused_before_either_engine_reads_a_row() {
    let database = TestDatabase::sqlite();
    let source = items(&database.settings());
    let refused = "field `sku` on `Item`: a table's row cannot run a rule of your own yet, so `where valid_sku` cannot go on a column. \
                   Write the rule on the record a form or an action takes, `type NewItem:` with `sku: String where valid_sku`, and make the row from it; \
                   a range, a length and `not_blank` work on a column";
    let for_the_interpreter = compile_to_ir(&source).expect_err("the check refuses the column");
    assert_eq!(for_the_interpreter.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), [refused]);

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write the program");
    let build = corvid_driver::build_native_to_disk(&path, &[]).expect("the build answers");
    assert!(build.output_path.is_none(), "no binary is made");
    assert_eq!(build.diagnostics.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), [refused]);
}

fn edits(settings: &str, agents: &str) -> String {
    format!("database reviews:\n{settings}\n\ntable Edit in reviews:\n    key proposal: String\n    key shelf: Int\n    title: String\n\n{agents}")
}

const SEED_EDITS: &str = "agent put(row: Edit) -> Int:\n    return match Edit.insert(row):\n        Ok(kept) -> kept.revision\n        Err(_) -> 0\n\n\
agent main() -> Int:\n    return put(Edit(\"p1\", 2, \"Persuasion\")) + put(Edit(\"p1\", 1, \"Odyssey\")) + put(Edit(\"p2\", 1, \"Emma\"))\n";

const READ_EDITS: &str = "agent find(proposal: String, shelf: Int) -> String:\n    return match Edit.get(proposal, shelf):\n        Some(edit) -> edit.title + \" r\" + edit.revision.to_string()\n        None -> \"none\"\n\n\
agent main() -> String:\n    return find(\"p1\", 1) + \" | \" + find(\"p1\", 2) + \" | \" + find(\"p2\", 1) + \" | \" + find(\"p2\", 2)\n";

/// A table keyed by two columns: rows sharing one key column stay apart,
/// and `get` takes both values, on both tiers alike.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_keyed_by_two_columns_is_read_alike_on_both() {
    let mut answers = Vec::new();
    for native in [false, true] {
        let database = TestDatabase::sqlite();
        let seed = edits(&database.settings(), SEED_EDITS);
        database.create_tables(&seed).await;
        let seed_ir = compile_to_ir(&seed).unwrap_or_else(|d| panic!("seed: {d:#?}"));
        run_ir_with_runtime(&seed_ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("the rows are stored");
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, path) = program_at(dir.path(), &edits(&database.settings(), READ_EDITS));
        answers.push(if native { built(&database, &path) } else { interpreted(run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await) });
        database.finish().await;
    }
    assert_eq!(answers[0], Ok("Odyssey r1 | Persuasion r1 | Emma r1 | none".to_string()), "the interpreter's answer");
    assert_eq!(answers[1], answers[0], "the built binary's answer is the interpreter's");
}

/// A table whose column is a record, and the record holds a calc rule. The
/// check lets the column through, though no decoder runs a calc rule yet,
/// so both engines stop every read of the row alike, for a value the rule
/// accepts. Held until a stored row runs its rule, or the check refuses
/// this column as it refuses a calc rule written on a column itself.
fn parts(settings: &str) -> String {
    format!(
        "calc valid_sku(s: String) -> Bool:\n    return s.starts_with(\"SKU-\")\n\n\
         type Part:\n    sku: String where valid_sku\n\n\
         database shop:\n{settings}\n\n\
         table Item in shop:\n    key id: Int\n    part: Part\n\n\
         agent main() -> String:\n    stored = Item.insert(Item(1, Part(\"SKU-1\")))\n    return match Item.get(1):\n        Some(i) -> i.part.sku\n        None -> \"absent\"\n"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_record_column_with_a_calc_rule_fails_the_read_alike_on_both() {
    let interpreter_db = TestDatabase::sqlite();
    let source = parts(&interpreter_db.settings());
    interpreter_db.create_tables(&source).await;
    let dir = tempfile::tempdir().expect("tempdir");
    let (ir, _) = program_at(dir.path(), &source);
    let on_interpreter = interpreted(run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await);
    interpreter_db.finish().await;

    let native_db = TestDatabase::sqlite();
    let source = parts(&native_db.settings());
    native_db.create_tables(&source).await;
    let dir = tempfile::tempdir().expect("tempdir");
    let (_, path) = program_at(dir.path(), &source);
    let on_native = built(&native_db, &path);
    native_db.finish().await;

    let said = on_interpreter.expect_err("the interpreter stops the read");
    let said = said.split_once("] ").map_or(said.as_str(), |(_, said)| said).to_string();
    assert!(said.contains("which decoding cannot check yet"), "{said}");
    let native = on_native.expect_err("the built binary stops the read");
    assert_eq!(native.lines().next(), Some(format!("corvid: {said}").as_str()), "the interpreter said: {said}");
}
