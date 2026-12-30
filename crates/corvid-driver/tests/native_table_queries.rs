//! A query's rows read in native code are the interpreter's: the same
//! program, `where` with every kind of condition, `order_by`,
//! `descending` and `take`, run on the interpreter and as a built binary,
//! each against its own database made by the same migration and filled
//! with the same rows. Both build the database's filter with the
//! runtime's one builder (`corvid_runtime::tables::DeclaredQuery`), and
//! both answer an aggregate with its one implementation
//! (`Runtime::answer_aggregate`).

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// A shelf of books, and the holds placed on some of them.
fn library(settings: &str, agents: &str) -> String {
    format!(
        "database library:\n{settings}\n\n\
         table Book in library:\n    key id: Int\n    title: String\n    copies: Int\n    price: Decimal\n    lent: Bool\n    due: Option<Int>\n\n\
         table Hold in library:\n    key book: Int\n    active: Bool\n\n\
         {agents}"
    )
}

/// Puts the rows every query finds. It writes, so it runs on the
/// interpreter only.
const SEED: &str = "agent book(row: Book) -> Int:\n    return match Book.insert(row):\n        Ok(kept) -> kept.revision\n        Err(_) -> 0\n\n\
agent hold(row: Hold) -> Int:\n    return match Hold.insert(row):\n        Ok(kept) -> kept.revision\n        Err(_) -> 0\n\n\
agent main() -> Int:\n    a = book(Book(1, \"Dune\", 3, 9.99, false, None))\n    b = book(Book(2, \"Emma\", 0, 4.50, true, Some(12)))\n    c = book(Book(3, \"Ulysses\", 7, 15.00, false, None))\n    d = book(Book(4, \"Beloved\", 1, 8.25, true, Some(3)))\n    e = hold(Hold(2, true))\n    f = hold(Hold(3, false))\n    g = hold(Hold(4, true))\n    return a + b + c + d + e + f + g\n";

/// Every kind of condition a query runs in the database.
const QUERIES: &str = "agent titles(rows: List<Book>) -> String:\n    out = \"\"\n    for b in rows:\n        out = out + b.title + \",\"\n    return out\n\n\
agent main() -> String:\n    few = 2\n    cheap = titles(Book.where(fn (b) -> b.price < 9.00 or b.copies > 5).order_by(fn (b) -> b.title))\n    \
numbers = titles(Book.where(fn (b) -> b.copies <= 3 and not b.lent).order_by(fn (b) -> b.id))\n    \
named = titles(Book.where(fn (b) -> b.title.contains(\"e\") or b.title.starts_with(\"D\")).order_by(fn (b) -> b.copies).descending().take(few))\n    \
undated = titles(Book.where(fn (b) -> b.due == None).order_by(fn (b) -> b.title).descending())\n    \
listed = titles(Book.where(fn (b) -> [1, 3, 9].contains(b.id)).order_by(fn (b) -> b.id))\n    \
held = titles(Book.where(fn (b) -> Hold.where(fn (h) -> h.active).keys().contains(b.id)).order_by(fn (b) -> b.id))\n    \
none = titles(Book.where(fn (b) -> b.copies > 100))\n    \
every = titles(Book.all().order_by(fn (b) -> b.price).take(3))\n    \
return cheap + \" | \" + numbers + \" | \" + named + \" | \" + undated + \" | \" + listed + \" | \" + held + \" | \" + none + \" | \" + every\n";

/// The answer both tiers must give.
const EXPECTED: &str = "Beloved,Emma,Ulysses, | Dune, | Ulysses,Dune, | Ulysses,Dune, | Dune,Ulysses, | Emma,Beloved, |  | Emma,Beloved,Dune,";

/// One tier's own database, made by the same migration and filled by the
/// same seed, and the program that queries it.
async fn seeded(database: &TestDatabase, dir: &std::path::Path, queries: &str) -> (corvid_ir::IrFile, std::path::PathBuf) {
    let seed = library(&database.settings(), SEED);
    let program = library(&database.settings(), queries);
    // Migrated where the built program starts, as it checks at start, with
    // the indexes its queries need.
    database.migrate_tables_in(&program, dir).await;
    let seed_ir = compile_to_ir(&seed).unwrap_or_else(|d| panic!("seed: {d:#?}"));
    run_ir_with_runtime(&seed_ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("the rows are stored");
    let path = dir.join("main.cor");
    std::fs::write(&path, &program).expect("write the program");
    let ir = compile_to_ir_with_config_at_path(&program, &path, None).unwrap_or_else(|d| panic!("queries: {d:#?}"));
    (ir, path)
}

/// Runs the built binary for `path`, which must be native, and returns
/// its answer, checking that it freed everything it made.
fn built_answer(ir: &corvid_ir::IrFile, path: &std::path::Path, label: &str) -> String {
    native_ability(ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    answer_of(&built.output_path.expect("a binary"), path, label)
}

/// The program built as `corvid run --target native` builds it, with no
/// check of its tables at start, since `corvid run` has asked already: the
/// failing database stands for one that fails after the program started,
/// which a program `corvid build` makes refuses to start on
/// (`a_built_program_checks_its_tables_before_it_starts`).
fn built_without_the_start_check(ir: &corvid_ir::IrFile, path: &std::path::Path) -> std::path::PathBuf {
    corvid_codegen_cl::build_native_to_disk_with(ir, "main", &path.with_file_name("main"), &[], corvid_codegen_cl::BuiltFor::default()).expect("builds")
}

/// What the binary at `binary` printed, started in `path`'s folder, after
/// checking it freed what it made.
fn answer_of(binary: &std::path::Path, path: &std::path::Path, label: &str) -> String {
    let dir = path.parent().expect("the program's folder");
    let output = std::process::Command::new(binary).current_dir(dir).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "on {label}: stderr={stderr}");
    let count = |name: &str| -> i64 {
        stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
    };
    assert_eq!(count("ALLOCS"), count("RELEASES"), "on {label}: {stderr}");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_querys_rows_are_the_same_on_the_interpreter_and_built() {
    for interpreter_db in TestDatabase::every_engine().await {
        let label = interpreter_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, _) = seeded(&interpreter_db, dir.path(), QUERIES).await;
        let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("queries on the interpreter");
        assert_eq!(interpreted, corvid_vm::Value::String(EXPECTED.into()), "the interpreter's answer on {label}");
        interpreter_db.finish().await;
    }
    for native_db in TestDatabase::every_engine().await {
        let label = native_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, path) = seeded(&native_db, dir.path(), QUERIES).await;
        assert_eq!(built_answer(&ir, &path, &label), EXPECTED, "the built binary's answer on {label}");
        native_db.finish().await;
    }
}

/// Queries a table whose database was never migrated: the failure is an
/// outage a `try` catches, around the query and around an agent that
/// queries, on both tiers.
const QUERY_UNDER_TRY: &str = "agent count_lent() -> Int:\n    return Book.where(fn (b) -> b.lent).length()\n\n\
agent main() -> String:\n    rows = try Book.where(fn (b) -> b.copies > 0).length() else -2\n    lent = try count_lent() else -1\n    return rows.to_string() + \" | \" + lent.to_string()\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_try_catches_a_failing_query_on_the_interpreter_and_built() {
    let expected = "-2 | -1";
    for interpreter_db in TestDatabase::every_engine().await {
        let label = interpreter_db.label();
        let source = library(&interpreter_db.settings(), QUERY_UNDER_TRY);
        let ir = compile_to_ir(&source).unwrap_or_else(|d| panic!("{d:#?}"));
        let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("caught on the interpreter");
        assert_eq!(interpreted, corvid_vm::Value::String(expected.into()), "the interpreter's answer on {label}");
        interpreter_db.finish().await;
    }
    for native_db in TestDatabase::every_engine().await {
        let label = native_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let source = library(&native_db.settings(), QUERY_UNDER_TRY);
        let path = dir.path().join("main.cor");
        std::fs::write(&path, &source).expect("write the program");
        let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
        let binary = built_without_the_start_check(&ir, &path);
        assert_eq!(answer_of(&binary, &path, &label), expected, "the built binary's answer on {label}");
        native_db.finish().await;
    }
}

/// Every ungrouped aggregate stage. The grouped ones are below.
const AGGREGATES: &str = "agent shown(value: Option<Int>) -> String:\n    return match value:\n        Some(n) -> n.to_string()\n        None -> \"none\"\n\n\
agent money(value: Option<Decimal>) -> String:\n    return match value:\n        Some(d) -> d.to_string()\n        None -> \"none\"\n\n\
agent ids(keys: List<Int>) -> String:\n    out = \"\"\n    for k in keys:\n        out = out + k.to_string() + \",\"\n    return out\n\n\
agent main() -> String:\n    every = Book.all().count()\n    lent = Book.where(fn (b) -> b.lent).count()\n    \
copies = Book.all().sum(fn (b) -> b.copies)\n    price = Book.all().sum(fn (b) -> b.price)\n    \
cheapest = money(Book.all().min(fn (b) -> b.price))\n    dearest = money(Book.where(fn (b) -> b.copies < 5).max(fn (b) -> b.price))\n    \
soonest = shown(Book.all().min(fn (b) -> b.due))\n    unmatched = shown(Book.where(fn (b) -> b.copies > 100).max(fn (b) -> b.copies))\n    \
stocked = ids(Book.where(fn (b) -> b.copies > 0).keys())\n    \
return every.to_string() + \" \" + lent.to_string() + \" | \" + copies.to_string() + \" \" + price.to_string() + \" | \" + cheapest + \" \" + dearest + \" \" + soonest + \" \" + unmatched + \" | \" + stocked\n";

const AGGREGATED: &str = "4 2 | 11 37.74 | 4.50 9.99 3 none | 1,3,4,";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_ungrouped_aggregate_is_the_same_on_the_interpreter_and_built() {
    for interpreter_db in TestDatabase::every_engine().await {
        let label = interpreter_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, _) = seeded(&interpreter_db, dir.path(), AGGREGATES).await;
        let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("aggregates on the interpreter");
        assert_eq!(interpreted, corvid_vm::Value::String(AGGREGATED.into()), "the interpreter's answer on {label}");
        interpreter_db.finish().await;
    }
    for native_db in TestDatabase::every_engine().await {
        let label = native_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, path) = seeded(&native_db, dir.path(), AGGREGATES).await;
        assert_eq!(built_answer(&ir, &path, &label), AGGREGATED, "the built binary's answer on {label}");
        native_db.finish().await;
    }
}

/// The grouped stages over a `String` column, written out in the order the
/// map holds its keys, so a map built in another order than the
/// database's shows. A key native maps do not hold (`Bool`, `Int`) is
/// refused by name (`native_table_reads.rs`).
const GROUPED: &str = "agent counted(groups: Map<String, Int>) -> String:\n    out = \"\"\n    for title in groups.keys():\n        out = out + title + \"=\" + groups[title].unwrap_or(-1).to_string() + \",\"\n    return out\n\n\
agent priced(groups: Map<String, Decimal>) -> String:\n    out = \"\"\n    for title in groups.keys():\n        out = out + title + \"=\" + groups[title].unwrap_or(0.00).to_string() + \",\"\n    return out\n\n\
agent main() -> String:\n    every = counted(Book.all().count_by(fn (b) -> b.title))\n    \
lent = counted(Book.where(fn (b) -> b.lent).count_by(fn (b) -> b.title))\n    \
copies = counted(Book.all().sum_by(fn (b) -> b.title, fn (b) -> b.copies))\n    \
prices = priced(Book.where(fn (b) -> b.copies > 0).sum_by(fn (b) -> b.title, fn (b) -> b.price))\n    \
none = counted(Book.where(fn (b) -> b.copies > 100).count_by(fn (b) -> b.title))\n    \
return every + \" | \" + lent + \" | \" + copies + \" | \" + prices + \" | \" + none\n";

/// What both tiers give, the keys in the order the database gave them.
const GROUPED_ANSWER: &str = "Beloved=1,Dune=1,Emma=1,Ulysses=1, | Beloved=1,Emma=1, | Beloved=1,Dune=3,Emma=0,Ulysses=7, | Beloved=8.25,Dune=9.99,Ulysses=15.00, |";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grouped_total_by_text_is_the_same_on_the_interpreter_and_built() {
    grouped_alike(GROUPED, GROUPED_ANSWER).await;
}

/// Totals grouped by a number and by a truth value: maps keyed by an
/// `Int` and a `Bool`, which a built program holds as their values. And
/// by a decimal, whose key is found by value whatever its scale, as the
/// interpreter finds it.
const GROUPED_BY_VALUE: &str = "agent by_count(groups: Map<Int, Int>) -> String:\n    out = \"\"\n    for copies in groups.keys():\n        out = out + copies.to_string() + \"=\" + groups[copies].unwrap_or(-1).to_string() + \",\"\n    return out\n\n\
agent by_flag(groups: Map<Bool, Int>) -> String:\n    out = \"\"\n    for lent in groups.keys():\n        out = out + lent.to_string() + \"=\" + groups[lent].unwrap_or(-1).to_string() + \",\"\n    return out\n\n\
agent by_price(groups: Map<Decimal, Int>) -> String:\n    return groups[9.990].unwrap_or(-1).to_string() + \",\" + groups.length().to_string()\n\n\
agent main() -> String:\n    copies = by_count(Book.all().count_by(fn (b) -> b.copies))\n    \
lent = by_flag(Book.all().count_by(fn (b) -> b.lent))\n    \
stock = by_flag(Book.all().sum_by(fn (b) -> b.lent, fn (b) -> b.copies))\n    \
none = by_count(Book.where(fn (b) -> b.copies > 100).count_by(fn (b) -> b.copies))\n    \
priced = by_price(Book.all().count_by(fn (b) -> b.price))\n    \
return copies + \" | \" + lent + \" | \" + stock + \" | \" + none + \" | \" + priced\n";

const GROUPED_BY_VALUE_ANSWER: &str = "0=1,1=1,3=1,7=1, | false=2,true=2, | false=10,true=1, |  | 1,4";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grouped_total_by_a_number_or_a_flag_is_the_same_on_the_interpreter_and_built() {
    grouped_alike(GROUPED_BY_VALUE, GROUPED_BY_VALUE_ANSWER).await;
}

/// Run `program` on the interpreter and built, on every engine, each with
/// its own seeded database: both answer `expected`.
async fn grouped_alike(program: &str, expected: &str) {
    let mut interpreted_answers = Vec::new();
    for interpreter_db in TestDatabase::every_engine().await {
        let label = interpreter_db.label();
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, _) = seeded(&interpreter_db, dir.path(), program).await;
        let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("grouped totals on the interpreter");
        let corvid_vm::Value::String(answer) = interpreted else { panic!("a text answer on {label}: {interpreted:?}") };
        assert_eq!(answer.trim(), expected, "the interpreter's answer on {label}");
        interpreted_answers.push((label, answer.trim().to_string()));
        interpreter_db.finish().await;
    }
    for (native_db, (label, interpreted)) in TestDatabase::every_engine().await.into_iter().zip(interpreted_answers) {
        assert_eq!(native_db.label(), label, "the engines come in the same order");
        let dir = tempfile::tempdir().expect("tempdir");
        let (ir, path) = seeded(&native_db, dir.path(), program).await;
        assert_eq!(built_answer(&ir, &path, &label), interpreted, "the built binary's answer on {label}");
        native_db.finish().await;
    }
}
