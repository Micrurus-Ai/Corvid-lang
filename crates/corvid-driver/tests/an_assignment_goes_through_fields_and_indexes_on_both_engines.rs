//! `bill.rows[0] = 4` and `orders[i].paid = true`: an assignment whose path
//! goes through fields and indexes together did what it says under
//! `corvid run` and was refused by `corvid build`, and so was `+=` on text
//! held in a list or a map. Each program here runs on the interpreter and
//! as a built program, and both give the same answer or stop alike.

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime, Runtime, Value};
use std::process::Command;

/// What the interpreter answers or stops with, and what a built program
/// prints on standard output and standard error.
async fn on_both(program: &str) -> (Result<String, String>, (bool, String, String)) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).unwrap_or_else(|errors| panic!("{program}\n{errors:#?}"));
    let answered = match run_ir_with_runtime(&ir, None, vec![], &Runtime::builder().build()).await {
        Ok(Value::String(text)) => Ok(text.to_string()),
        Ok(other) => panic!("a text, got {other:?}"),
        Err(stopped) => Err(stopped.to_string()),
    };
    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary).output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_string();
    (answered, (output.status.success(), text(&output.stdout), text(&output.stderr)))
}

async fn both_answer(program: &str, expected: &str) {
    let (interpreted, (ran, built, error)) = on_both(program).await;
    assert_eq!(interpreted.as_deref(), Ok(expected), "the interpreter");
    assert!(ran, "the built program stopped: {error}");
    assert_eq!(built, expected, "the built program");
}

const TYPES: &str = r#"
type Line:
    name: String
    price: Decimal
    count: Int

type Bill:
    rows: List<Int>
    lines: List<Line>
    notes: List<String>
    seen: Map<String, Int>
    share: List<Float>
"#;

const BILL: &str = r#"
fn bill() -> Bill:
    return Bill([1, 2, 3], [Line("tea", 2.50, 1), Line("cake", 4.00, 2)], ["a", "b"], {"ana": 1}, [0.5])
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_path_of_fields_and_indexes_is_assigned_to_alike() {
    let program = format!(
        r#"{TYPES}{BILL}
agent main() -> String:
    b = bill()
    other = b
    b.rows[0] = 40
    b.rows[1] += 5
    b.lines[1].price = 9.75
    b.lines[1].price += 0.25
    b.lines[0].count *= 7
    b.lines[0].name = "green " + b.lines[0].name
    b.lines[0].name += "!"
    b.notes[1] = "bee"
    b.notes[1] += "s"
    b.seen["ana"] += 4
    b.seen["ben"] = 2
    b.share[0] = 2
    bills = [bill(), b]
    for i in range(0, 2):
        bills[i].rows[i + 1] = 100 + i
    bills[0].lines[1] = Line("pie", 1.00, 3)
    first = bills[0]
    said = other.rows[0].to_string() + " " + other.rows[1].to_string() + " " + other.rows[2].to_string()
    said += " " + other.lines[1].price.to_string() + " " + other.lines[0].count.to_string() + " " + other.lines[0].name
    said += " " + other.notes[1] + " " + other.seen["ana"].unwrap_or(0).to_string() + " " + other.seen["ben"].unwrap_or(0).to_string()
    said += " " + other.share[0].to_string() + " " + first.rows[1].to_string() + " " + first.lines[1].name
    return said
"#
    );
    both_answer(&program, "40 7 101 10.00 7 green tea! bees 5 2 2.0 100 pie").await;
}

/// The indexes, then the value, then the path: a value that replaces the
/// list the path goes through has its own list assigned to.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_path_is_followed_after_the_value_is_known() {
    let program = format!(
        r#"{TYPES}{BILL}
agent swap(b: Bill) -> Int:
    b.rows = [7, 8, 9]
    return 5

agent main() -> String:
    b = bill()
    old = b.rows
    b.rows[0] += swap(b)
    return old[0].to_string() + " " + b.rows[0].to_string() + " " + b.rows[1].to_string()
"#
    );
    both_answer(&program, "1 12 8").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn text_in_a_list_or_a_map_is_added_to() {
    let program = r#"
agent main() -> String:
    words = ["a", "b"]
    words[0] += "x"
    words[0] += words[0]
    lines = [["p"], ["q"]]
    lines[1][0] += "!"
    by_name = {"ana": "hi"}
    by_name["ana"] += " there"
    return words[0] + " " + words[1] + " " + lines[1][0] + " " + by_name["ana"].unwrap_or("")
"#;
    both_answer(program, "axax b q! hi there").await;
}

/// A place that is not there stops both, in the same words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_place_that_is_not_there_stops_both() {
    for (line, said) in [
        ("b.rows[9] = 1", "9"),
        ("b.lines[9].count = 1", "9"),
        ("b.notes[9] += \"x\"", "9"),
        ("b.seen[\"zoe\"] += 1", "zoe"),
    ] {
        let program = format!("{TYPES}{BILL}\nagent main() -> String:\n    b = bill()\n    {line}\n    return \"went on\"\n");
        let (interpreted, (ran, built, error)) = on_both(&program).await;
        let stopped = interpreted.expect_err(line);
        assert!(stopped.contains(said), "{line}: {stopped}");
        assert!(!ran && !built.contains("went on"), "{line}: {built}");
        assert!(error.contains(said), "{line}: the built program said {error}, the interpreter {stopped}");
    }
}

/// The rule of a field is held when the field is reached through a list.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_field_reached_through_a_list_holds_its_rule() {
    let program = r#"
type Seat:
    row: Int where between(1, 20)

type Hall:
    seats: List<Seat>

agent main() -> String:
    hall = Hall([Seat(3)])
    hall.seats[0].row = 20
    hall.seats[0].row = hall.seats[0].row + 1
    return "went on"
"#;
    let (interpreted, (ran, built, error)) = on_both(program).await;
    let stopped = interpreted.expect_err("21 is refused");
    assert!(stopped.contains("row"), "{stopped}");
    assert!(!ran && !built.contains("went on"), "{built}");
    assert!(error.contains("row"), "{error}");
}
