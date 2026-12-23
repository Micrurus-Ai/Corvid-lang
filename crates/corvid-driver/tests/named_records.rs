//! A record built with named fields, `Point { x: 1, y: 2 }`, with or
//! without the rest of another (`Point { x: 1, ..other }`), is built by a
//! native program as the interpreter builds it: the spread first, then the
//! named fields in the order the source writes them, then each field's
//! rule. Each program runs on the interpreter and as a built binary, the
//! answers are compared, and the binary frees everything it made.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;

const TYPES: &str = "\
type Card:
    title: String
    tags: List<String>
    weight: Float
    points: Int where between(0, 10)

calc made(title: String) -> Card:
    return Card(title, [title], 1.5, 1)

calc eleven() -> Int:
    return 11

";

/// What `main` answers on the interpreter, and what the built binary
/// printed, whether it succeeded, and its stderr.
async fn both_ways(main: &str) -> (Result<String, String>, (bool, String, String)) {
    let source = format!("{TYPES}{main}");
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write");
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build())
        .await
        .map(|value| match value {
            corvid_vm::Value::String(text) => text.to_string(),
            other => panic!("main answers text, not {other:?}"),
        })
        .map_err(|error| error.to_string());
    corvid_driver::native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (interpreted, (output.status.success(), stdout, String::from_utf8_lossy(&output.stderr).to_string()))
}

fn count(stderr: &str, name: &str) -> i64 {
    stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
}

/// Every way of writing one: all fields in another order, a spread that is
/// a name and one that is a call, a whole number in a `Float` field, and
/// the result written out as JSON, which names the fields in the order the
/// type declares them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_built_with_named_fields_is_the_same_on_both() {
    let main = "\
agent main() -> String:
    whole = Card { points: 4, weight: 2, tags: [\"a\", \"b\"], title: \"Whole\" }
    named = Card { title: \"Renamed\", ..whole }
    called = Card { points: 9, ..made(\"Made\") }
    last = Card { tags: named.tags, ..called }
    return whole.to_json() + \" | \" + named.to_json() + \" | \" + called.to_json() + \" | \" + last.to_json() + \" | \" + whole.title
";
    let (interpreted, (succeeded, printed, stderr)) = both_ways(main).await;
    let interpreted = interpreted.expect("the interpreter answers");
    assert!(succeeded, "stderr={stderr}");
    assert_eq!(printed, interpreted, "the built binary's answer");
    assert!(interpreted.contains("\"title\":\"Renamed\""), "{interpreted}");
    assert_eq!(count(&stderr, "ALLOCS"), count(&stderr, "RELEASES"), "{stderr}");
}

/// A named field outside its rule stops the run with the same sentence on
/// both, with the spread or without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_named_field_outside_its_rule_stops_both() {
    for built in ["Card { points: eleven(), ..made(\"Made\") }", "Card { title: \"T\", tags: [], weight: 1.0, points: eleven() }"] {
        let main = format!("agent main() -> String:\n    card = {built}\n    return card.title\n");
        let (interpreted, (succeeded, printed, stderr)) = both_ways(&main).await;
        let refused = interpreted.expect_err("the interpreter stops the run");
        let sentence = "`Card.points`: Write a number between 0 and 10 (this value is 11, which `between(0, 10)` refuses)";
        assert!(refused.contains(sentence), "the interpreter said: {refused}");
        assert!(!succeeded, "the built binary stops: printed {printed}");
        assert!(stderr.contains(sentence), "the built binary said: {stderr}");
    }
}
