//! A built program writes a table's rows as the interpreter does:
//! `insert`, `add`, `save` and `delete`, with each conflict they answer
//! (`Taken`, `Changed`, `Deleted`), and a value outside its field's rule
//! stopped before `add` writes it. Each program runs on the interpreter and
//! as a built binary, each on its own database made by the same migration,
//! and the answers are compared.

use corvid_driver::{compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// Three tables: one keyed by the program, one the table numbers with a
/// `unique` rule and a field rule, and one it numbers with neither.
fn board(settings: &str, main: &str) -> String {
    format!(
        "database board:\n{settings}\n\n\
         table Shelf in board:\n    key shelf: Int\n    title: String\n    tags: List<String>\n\n\
         table Card in board:\n    key id: Int numbered\n    title: String\n    points: Int where between(0, 10)\n    unique title\n\n\
         table Note in board:\n    key id: Int numbered\n    text: String\n\n\
         table Edit in board:\n    key proposal: String\n    key shelf: Int\n    title: String\n\n\
         agent inserted(row: Shelf) -> String:\n    return match Shelf.insert(row):\n        Ok(stored) -> \"inserted r\" + stored.revision.to_string()\n        Err(Taken(holder)) -> \"taken by \" + holder.title\n\n\
         agent saved(row: Shelf) -> String:\n    return match Shelf.save(row):\n        Ok(stored) -> \"saved r\" + stored.revision.to_string()\n        Err(conflict) -> described(conflict)\n\n\
         agent deleted(row: Shelf) -> String:\n    return match Shelf.delete(row):\n        Ok(gone) -> \"deleted \" + gone.title\n        Err(conflict) -> described(conflict)\n\n\
         agent described(conflict: Conflict<Shelf>) -> String:\n    return match conflict:\n        Changed(row) -> \"changed to r\" + row.revision.to_string() + \" \" + row.title\n        Deleted -> \"already gone\"\n        Taken(holder) -> \"taken by \" + holder.title\n\n\
         agent added(title: String, points: Int) -> String:\n    return match Card.add(title, points):\n        Ok(card) -> \"card \" + card.id.to_string() + \" with \" + card.points.to_string()\n        Err(Taken(holder)) -> \"taken by card \" + holder.id.to_string()\n\n\
         {main}"
    )
}

const EVERY_WRITE: &str = "agent main() -> String:\n    first = inserted(Shelf(1, \"Reading\", [\"fiction\"]))\n    again = inserted(Shelf(1, \"Other\", []))\n    stale = Shelf(1, \"Reading\", [\"fiction\"], 1)\n    renamed = saved(Shelf(1, \"Novels\", [\"fiction\", \"long\"], 1))\n    lost = saved(Shelf(1, \"Lost\", [], 1))\n    kept = deleted(stale)\n    fresh = Shelf(1, \"Novels\", [\"fiction\", \"long\"], 2)\n    gone = deleted(fresh)\n    orphan = saved(fresh)\n    design = added(\"Design\", 3)\n    taken = added(\"Design\", 5)\n    write = added(\"Write\", 10)\n    note = Note.add(\"hello\")\n    return first + \" | \" + again + \" | \" + renamed + \" | \" + lost + \" | \" + kept + \" | \" + gone + \" | \" + orphan + \" | \" + design + \" | \" + taken + \" | \" + write + \" | note \" + note.id.to_string() + \" \" + note.text\n";

/// What `main` gives on the interpreter, and what the built binary prints
/// with whether it succeeded and what it said on stderr, each on its own
/// new database of `database`'s engine.
async fn both_ways(main: &str) -> (Result<String, String>, (bool, String, String)) {
    both_ways_after(main, "").await
}

/// [`both_ways`], with `sql` run on each new database after its migration:
/// rows the program did not write.
async fn both_ways_after(main: &str, sql: &str) -> (Result<String, String>, (bool, String, String)) {
    let interpreted = {
        let database = TestDatabase::sqlite();
        let source = board(&database.settings(), main);
        database.create_tables(&source).await;
        run_sql(&database, sql);
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("main.cor");
        std::fs::write(&path, &source).expect("write");
        let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await;
        database.finish().await;
        answer.map(|value| match value {
            corvid_vm::Value::String(text) => text.to_string(),
            other => panic!("main answers text, not {other:?}"),
        })
        .map_err(|error| error.to_string())
    };
    let database = TestDatabase::sqlite();
    let source = board(&database.settings(), main);
    // Migrated where the built program starts, as it checks at start.
    let dir = tempfile::tempdir().expect("tempdir");
    database.migrate_tables_in(&source, dir.path()).await;
    run_sql(&database, sql);
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write");
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary"))
        .current_dir(dir.path())
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("runs");
    database.finish().await;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (interpreted, (output.status.success(), stdout, String::from_utf8_lossy(&output.stderr).to_string()))
}

fn run_sql(database: &TestDatabase, sql: &str) {
    if sql.is_empty() {
        return;
    }
    let TestDatabase::Sqlite { path, .. } = database else { panic!("these tests run on SQLite") };
    rusqlite::Connection::open(path).expect("open").execute_batch(sql).expect("the rows are written");
}

fn count(stderr: &str, name: &str) -> i64 {
    stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_write_and_its_conflicts_are_the_same_on_the_interpreter_and_built() {
    let expected = "inserted r1 | taken by Reading | saved r2 | changed to r2 Novels | changed to r2 Novels | deleted Novels | already gone | card 1 with 3 | taken by card 1 | card 3 with 10 | note 1 hello";
    let (interpreted, (succeeded, printed, stderr)) = both_ways(EVERY_WRITE).await;
    assert_eq!(interpreted.as_deref(), Ok(expected), "the interpreter's answer");
    assert!(succeeded, "stderr={stderr}");
    assert_eq!(printed, expected, "the built binary's answer");
    // Every row, conflict, text and list the writes made is freed.
    assert_eq!(count(&stderr, "ALLOCS"), count(&stderr, "RELEASES"), "{stderr}");
}

/// `add` takes the row's values one by one, so no record is built to hold
/// a field's rule: each value is held against its field before the row is
/// written, on both tiers, with the same sentence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_outside_its_rule_is_stopped_before_add_writes_it_on_both() {
    let main = "agent main() -> String:\n    return added(\"Big\", 50)\n";
    let (interpreted, (succeeded, printed, stderr)) = both_ways(main).await;
    let refused = interpreted.expect_err("the interpreter stops the run");
    let sentence = "`Card.points`: Write a number between 0 and 10 (this value is 50, which `between(0, 10)` refuses)";
    assert!(refused.contains(sentence), "the interpreter said: {refused}");
    assert!(!succeeded, "the built binary stops: printed {printed}");
    assert!(stderr.contains(sentence), "the built binary said: {stderr}");
}

/// A table keyed by two columns: `get` takes both values, a repeated key
/// is `Taken`, and a save and a delete are checked on the whole key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_of_two_columns_is_the_same_on_the_interpreter_and_built() {
    let main = "agent put(row: Edit) -> String:\n    return match Edit.insert(row):\n        Ok(stored) -> \"added \" + stored.proposal + \"/\" + stored.shelf.to_string()\n        Err(Taken(holder)) -> \"taken by \" + holder.title\n\n\
agent find(proposal: String, shelf: Int) -> String:\n    return match Edit.get(proposal, shelf):\n        Some(edit) -> edit.title + \" r\" + edit.revision.to_string()\n        None -> \"none\"\n\n\
agent main() -> String:\n    a = put(Edit(\"p1\", 2, \"Persuasion\"))\n    b = put(Edit(\"p1\", 1, \"Odyssey\"))\n    again = put(Edit(\"p1\", 1, \"Other\"))\n    found = find(\"p1\", 1) + \" | \" + find(\"p1\", 2) + \" | \" + find(\"p2\", 1)\n    renamed = match Edit.save(Edit(\"p1\", 1, \"Iliad\", 1)):\n        Ok(saved) -> \"saved r\" + saved.revision.to_string()\n        Err(_) -> \"conflict\"\n    gone = match Edit.delete(Edit(\"p1\", 2, \"Persuasion\", 1)):\n        Ok(row) -> \"deleted \" + row.title\n        Err(_) -> \"kept\"\n    return a + \" | \" + b + \" | \" + again + \" | \" + found + \" | \" + renamed + \" | \" + gone + \" | \" + find(\"p1\", 1) + \" | \" + find(\"p1\", 2)\n";
    let expected = "added p1/2 | added p1/1 | taken by Odyssey | Odyssey r1 | Persuasion r1 | none | saved r2 | deleted Persuasion | Iliad r2 | none";
    let (interpreted, (succeeded, printed, stderr)) = both_ways(main).await;
    assert_eq!(interpreted.as_deref(), Ok(expected), "the interpreter's answer");
    assert!(succeeded, "stderr={stderr}");
    assert_eq!(printed, expected, "the built binary's answer");
    assert_eq!(count(&stderr, "ALLOCS"), count(&stderr, "RELEASES"), "{stderr}");
}

/// A row stored before its field's rule was tightened, here written with
/// plain SQL, is read on both tiers alike.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_value_that_breaks_its_rule_reads_the_same_both_ways() {
    let main = "agent main() -> String:\n    return match Card.get(7):\n        Some(card) -> card.title + \" \" + card.points.to_string()\n        None -> \"absent\"\n";
    let sql = "INSERT INTO \"Card\" (id, title, points, revision) VALUES (7, 'Old', 50, 1);";
    let (interpreted, (succeeded, printed, stderr)) = both_ways_after(main, sql).await;
    match &interpreted {
        Ok(answer) => {
            assert!(succeeded, "the interpreter answered {answer}, the built binary stopped: {stderr}");
            assert_eq!(&printed, answer, "the built binary's answer");
        }
        Err(refused) => {
            assert!(!succeeded, "the interpreter refused ({refused}), the built binary printed {printed}");
            let sentence = refused.split("] ").last().unwrap_or(refused);
            assert!(stderr.contains(sentence), "the interpreter said {refused}, the built binary {stderr}");
        }
    }
    eprintln!("both tiers: {interpreted:?}");
}

/// The starter board's shape: a row read, changed with a named record that
/// keeps the rest of it (`Card { title: to, ..card }`), and saved, all in a
/// `match` arm, with `Err(Deleted)` when there is no row. A changed field
/// outside its rule stops the run before the row is written, on both.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_changed_and_saved_in_a_match_arm_is_the_same_on_both() {
    let moved = "agent moved(id: Int, to: String) -> String:\n    saved = match Card.get(id):\n        Some(card) -> Card.save(Card { title: to, ..card })\n        None -> Err(Deleted)\n    return match saved:\n        Ok(card) -> card.title + \" r\" + card.revision.to_string() + \" with \" + card.points.to_string()\n        Err(Deleted) -> \"no card \" + id.to_string()\n        Err(_) -> \"conflict\"\n\n";
    let main = format!("{moved}agent main() -> String:\n    design = added(\"Design\", 3)\n    return moved(1, \"Plan\") + \" | \" + moved(1, \"Ship\") + \" | \" + moved(7, \"Lost\")\n");
    let expected = "Plan r2 with 3 | Ship r3 with 3 | no card 7";
    let (interpreted, (succeeded, printed, stderr)) = both_ways(&main).await;
    assert_eq!(interpreted.as_deref(), Ok(expected), "the interpreter's answer");
    assert!(succeeded, "stderr={stderr}");
    assert_eq!(printed, expected, "the built binary's answer");
    assert_eq!(count(&stderr, "ALLOCS"), count(&stderr, "RELEASES"), "{stderr}");

    let main = "calc fifty() -> Int:\n    return 50\n\nagent main() -> String:\n    design = added(\"Design\", 3)\n    saved = match Card.get(1):\n        Some(card) -> Card.save(Card { points: fifty(), ..card })\n        None -> Err(Deleted)\n    return match saved:\n        Ok(_) -> \"saved\"\n        Err(_) -> \"conflict\"\n";
    let (interpreted, (succeeded, printed, stderr)) = both_ways(main).await;
    let refused = interpreted.expect_err("the interpreter stops the run");
    let sentence = "`Card.points`: Write a number between 0 and 10 (this value is 50, which `between(0, 10)` refuses)";
    assert!(refused.contains(sentence), "the interpreter said: {refused}");
    assert!(!succeeded, "the built binary stops: printed {printed}");
    assert!(stderr.contains(sentence), "the built binary said: {stderr}");
}
