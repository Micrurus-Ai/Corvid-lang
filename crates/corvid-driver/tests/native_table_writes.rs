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
    let interpreted = {
        let database = TestDatabase::sqlite();
        let source = board(&database.settings(), main);
        database.create_tables(&source).await;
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
    database.create_tables(&source).await;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write");
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary"))
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("runs");
    database.finish().await;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (interpreted, (output.status.success(), stdout, String::from_utf8_lossy(&output.stderr).to_string()))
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
    let sentence = "`Card.points` must be between(0, 10), but this value is 50";
    assert!(refused.contains(sentence), "the interpreter said: {refused}");
    assert!(!succeeded, "the built binary stops: printed {printed}");
    assert!(stderr.contains(sentence), "the built binary said: {stderr}");
}
