//! B09 — every value of a refined field holds its refinement, however it
//! is built. A constant out of range is a compile error; a computed one
//! stops the run where the record is built or the field assigned, with
//! the field, the refinement and the value named; a stored row that
//! breaks one is refused when it is read.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const TYPES: &str = "
type Search:
    query: String where len_between(1, 200)
    limit: Int where between(1, 50)
";

fn compile_errors(body: &str) -> Vec<String> {
    match compile_to_ir(&format!("{TYPES}\n{body}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

async fn run(body: &str, args: Vec<Value>) -> Result<Value, String> {
    let ir = compile_to_ir(&format!("{TYPES}\n{body}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    run_ir_with_runtime(&ir, Some("main"), args, &Runtime::builder().build()).await.map_err(|e| e.to_string())
}

#[test]
fn a_constant_out_of_range_is_a_compile_error_wherever_it_is_given() {
    let constructor = compile_errors("agent main() -> Int:\n    search = Search(\"dune\", 500)\n    return search.limit\n");
    assert!(
        constructor.iter().any(|m| m == "`Search.limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses)"),
        "{constructor:#?}"
    );
    let literal = compile_errors("agent main() -> Int:\n    search = Search { query: \"\", limit: 5 }\n    return search.limit\n");
    assert!(
        literal.iter().any(|m| m == "`Search.query`: Write text of 1 to 200 characters (this value is \"\", which `len_between(1, 200)` refuses)"),
        "{literal:#?}"
    );
    let negative = compile_errors("agent main() -> Int:\n    search = Search(\"dune\", -1)\n    return search.limit\n");
    assert!(negative.iter().any(|m| m.contains("(this value is -1, which `between(1, 50)` refuses)")), "{negative:#?}");
    let fine = compile_errors("agent main() -> Int:\n    search = Search(\"dune\", 50)\n    return search.limit\n");
    assert!(fine.is_empty(), "{fine:#?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_computed_value_out_of_range_stops_where_the_record_is_built() {
    let body = "agent main(n: Int) -> Int:\n    search = Search(\"dune\", n)\n    return search.limit\n";
    assert_eq!(run(body, vec![Value::Int(20)]).await, Ok(Value::Int(20)));
    let stopped = run(body, vec![Value::Int(500)]).await.unwrap_err();
    assert!(stopped.contains("`Search.limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses)"), "{stopped}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_update_and_a_field_assignment_are_checked_too() {
    let update = "agent main(n: Int) -> Int:\n    base = Search(\"dune\", 10)\n    wider = Search { limit: n, ..base }\n    return wider.limit\n";
    assert_eq!(run(update, vec![Value::Int(40)]).await, Ok(Value::Int(40)));
    let stopped = run(update, vec![Value::Int(51)]).await.unwrap_err();
    assert!(stopped.contains("`Search.limit`: Write a number between 1 and 50 (this value is 51, which `between(1, 50)` refuses)"), "{stopped}");

    let assigned = "agent main(n: Int) -> Int:\n    search = Search(\"dune\", 10)\n    search.limit = n\n    return search.limit\n";
    let stopped = run(assigned, vec![Value::Int(0)]).await.unwrap_err();
    assert!(stopped.contains("`Search.limit`: Write a number between 1 and 50 (this value is 0, which `between(1, 50)` refuses)"), "{stopped}");
    let grown = "agent main(n: Int) -> Int:\n    search = Search(\"dune\", 45)\n    search.limit += n\n    return search.limit\n";
    let stopped = run(grown, vec![Value::Int(10)]).await.unwrap_err();
    assert!(stopped.contains("(this value is 55, which `between(1, 50)` refuses)"), "{stopped}");
}

/// A stored row that breaks its table's refinement was written outside
/// this program; reading it is refused rather than handed on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_row_that_breaks_a_refinement_is_refused_when_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let database = dir.path().join("library.sqlite").to_string_lossy().replace('\\', "/");
    let source = format!(
        "database library:\n    engine: sqlite\n    location: \"{database}\"\n\ntable Shelf:\n    key shelf: Int\n    title: String where len_between(1, 10)\n\nagent main() -> String:\n    return match Shelf.get(1):\n        Some(row) -> row.title\n        None -> \"none\"\n"
    );
    let connection = rusqlite::Connection::open(&database).expect("open");
    connection
        .execute_batch(
            "CREATE TABLE \"Shelf\" (\"shelf\" INTEGER PRIMARY KEY NOT NULL, \"title\" TEXT NOT NULL, \"revision\" INTEGER NOT NULL);
             INSERT INTO \"Shelf\" VALUES (1, 'a title far longer than ten', 1);",
        )
        .expect("seed a row written outside the program");
    drop(connection);
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let error = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.unwrap_err().to_string();
    assert!(error.contains("a stored `Shelf` row breaks `Shelf.title` must be len_between(1, 10)"), "{error}");
}

/// Native code checks refinements too (Refine-2), so a program that gives
/// a refined field a computed value compiles natively; the parity tests
/// in `corvid-codegen-cl` hold the two tiers' checks to one message.
#[test]
fn a_computed_refined_value_compiles_natively() {
    let ir = |body: &str| compile_to_ir(&format!("{TYPES}
{body}")).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let computed = ir("agent main(n: Int) -> Int:
    search = Search(\"dune\", n)
    return search.limit
");
    assert!(corvid_driver::native_ability(&computed).is_ok());
    let assigned = ir("agent main(n: Int) -> Int:
    search = Search(\"dune\", 20)
    search.limit = n
    return search.limit
");
    assert!(corvid_driver::native_ability(&assigned).is_ok());
}

/// A refused constant in a `test` is still a compile error, and its help
/// says how to test a refusal: read the value as the program receives it.
/// Outside a test the help is the plain one.
#[test]
fn a_refused_constant_in_a_test_says_how_to_test_a_refusal() {
    let help = |body: &str| -> String {
        let errors = compile_to_ir(&format!("{TYPES}\n{body}")).expect_err("a refused constant does not compile");
        errors.into_iter().find(|e| e.code == "E0402").and_then(|e| e.hint).expect("the error carries help")
    };
    let in_a_test = help("test too_many:\n    search = Search(\"dune\", 500)\n    assert search.limit == 500\n");
    assert!(in_a_test.contains("Search.from_json(") && in_a_test.contains("is_err()"), "{in_a_test}");

    let in_an_agent = help("agent main() -> Int:\n    search = Search(\"dune\", 500)\n    return search.limit\n");
    assert!(!in_an_agent.contains("from_json"), "{in_an_agent}");
    assert!(in_an_agent.contains("use a value the refinement admits"), "{in_an_agent}");
}
