//! `between(low, high)` holds a `Decimal` to a range, as it holds an
//! `Int` (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 1).
//!
//! Each program runs on the interpreter and as a built binary, and both
//! give the same answer or stop with the same sentence: a value at each
//! bound passes and one step past each is refused, compared by its digits,
//! wherever the value is made: a record built or updated, a field
//! assigned, a call with a ruled parameter, a table row written or read
//! back, and text read with `from_json`. A built run frees what it made.

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const TYPES: &str = "
type Money = Decimal

type Invoice:
    customer: String
    amount: Decimal where between(0.01, 100000)
    tip: Money where between(0, 50)
";

/// Reads `text` as the amount, so the value is computed and not a
/// constant the compiler would check itself.
const AMOUNT: &str = "
fn amount_of(text: String) -> Decimal:
    return match text.parse_decimal():
        Ok(amount) -> amount
        Err(why) -> -1
";

/// `source` built as native code and run: its output, or what it stopped
/// with. A run that finishes frees what it made.
fn built(source: &str) -> Result<String, String> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).expect("write the program");
    let ir = compile_to_ir_with_config_at_path(source, &path, None).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(stderr);
    }
    let count = |name: &str| -> i64 {
        stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
    };
    assert_eq!(count("ALLOCS"), count("RELEASES"), "a built run frees what it made: {stderr}");
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// What `main` of `source` answers on the interpreter, or the error it
/// stopped with.
async fn interpreted(source: &str) -> Result<String, String> {
    let ir = compile_to_ir(source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    match run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await {
        Ok(Value::String(answer)) => Ok(answer.to_string()),
        Ok(other) => panic!("expected text, got {other:?}"),
        Err(error) => Err(error.to_string()),
    }
}

/// `source` on both engines: the same answer from each, or a stop on each.
/// A stop answers the interpreter's error and the binary's error stream
/// together, so a sentence a test looks for must be in both.
async fn both_engines(source: &str) -> Result<String, String> {
    match (interpreted(source).await, built(source)) {
        (Ok(interpreted), Ok(built)) => {
            assert_eq!(built, interpreted, "the built binary answers as the interpreter does");
            Ok(interpreted)
        }
        (Err(interpreted), Err(built)) => Err(format!("{interpreted}\n--- built ---\n{built}")),
        (interpreted, built) => panic!("the engines disagree: interpreter {interpreted:?}, built {built:?}"),
    }
}

/// `body`, whose `main` takes the amount as text, as a whole program whose
/// `main` hands it `text`.
fn program(body: &str, text: &str) -> String {
    let body = body.replace("agent main(text: String) -> String:", "agent answer(text: String) -> String:");
    format!("{TYPES}{AMOUNT}\n{body}\nagent main() -> String:\n    return answer(\"{text}\")\n")
}

/// Runs `body`, whose `main` takes the amount as text, on both engines.
async fn run(body: &str, text: &str) -> Result<String, String> {
    both_engines(&program(body, text)).await
}

/// Runs `body` on the interpreter alone, for what native code refuses by
/// name for every type.
async fn run_interpreted(body: &str, text: &str) -> Result<String, String> {
    interpreted(&program(body, text)).await
}

/// `sentence` is in both engines' words for a stop.
#[track_caller]
fn stopped_with(stop: &str, sentence: &str) {
    let (interpreted, built) = stop.split_once("\n--- built ---\n").expect("a stop from both engines");
    assert!(interpreted.contains(sentence), "the interpreter: {interpreted}\nexpected: {sentence}");
    assert!(built.contains(&format!("corvid: runtime error: {sentence}")) || built.contains(sentence), "the built binary: {built}\nexpected: {sentence}");
}

/// Each bound passes with its scale kept, and one step past each is
/// refused where the record is built. `0.01` and `0.009` differ by a
/// thousandth; `100000.00` is the bound and `100000.01` is past it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_at_each_bound_passes_and_one_past_it_is_refused() {
    let body = "agent main(text: String) -> String:\n    return Invoice(\"ana\", amount_of(text), 0).amount.to_string()\n";
    for inside in ["0.01", "0.010", "19.90", "100000", "100000.00"] {
        assert_eq!(run(body, inside).await, Ok(inside.to_string()));
    }
    for outside in ["0.009", "0", "0.00", "100000.01", "100000.000001"] {
        let stopped = run(body, outside).await.unwrap_err();
        stopped_with(&stopped, &format!("`Invoice.amount` must be between(0.01, 100000), but this value is {outside}"));
    }
}

/// Whole bounds on a `Decimal`, here through an alias, are the same kind
/// of range: `50.00` is the bound, `50.01` is past it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn whole_bounds_on_a_decimal_are_compared_exactly_too() {
    let body = "agent main(text: String) -> String:\n    return Invoice(\"ana\", 1, amount_of(text)).tip.to_string()\n";
    assert_eq!(run(body, "0").await, Ok("0".into()));
    assert_eq!(run(body, "50.00").await, Ok("50.00".into()));
    let over = run(body, "50.01").await.unwrap_err();
    stopped_with(&over, "`Invoice.tip` must be between(0, 50), but this value is 50.01");
    let under = run(body, "-0.01").await.unwrap_err();
    stopped_with(&under, "`Invoice.tip` must be between(0, 50), but this value is -0.01");
}

/// A record update, a field assignment and arithmetic that carries a
/// field out of its range are refused as a new record is. The update and
/// the assignment run on both engines. Native code does not run a
/// compound assignment to a field (`invoice.amount += x`) yet, for any
/// type, and refuses such a program by name; that one runs on the
/// interpreter until it does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_update_and_a_field_assignment_are_checked_too() {
    let update = "agent main(text: String) -> String:\n    base = Invoice(\"ana\", 10, 0)\n    changed = Invoice { amount: amount_of(text), ..base }\n    return changed.amount.to_string()\n";
    assert_eq!(run(update, "100000.00").await, Ok("100000.00".into()));
    let stopped = run(update, "100000.01").await.unwrap_err();
    stopped_with(&stopped, "`Invoice.amount` must be between(0.01, 100000), but this value is 100000.01");

    let assigned = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 10, 0)\n    invoice.amount = amount_of(text)\n    return invoice.amount.to_string()\n";
    assert_eq!(run(assigned, "0.01").await, Ok("0.01".into()));
    let stopped = run(assigned, "0.009").await.unwrap_err();
    stopped_with(&stopped, "`Invoice.amount` must be between(0.01, 100000), but this value is 0.009");

    let grown = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 99999.99, 0)\n    invoice.amount += amount_of(text)\n    return invoice.amount.to_string()\n";
    assert_eq!(run_interpreted(grown, "0.01").await, Ok("100000.00".into()));
    let stopped = run_interpreted(grown, "0.02").await.unwrap_err();
    assert!(stopped.contains("`Invoice.amount` must be between(0.01, 100000), but this value is 100000.01"), "{stopped}");

    let ir = compile_to_ir(&program(grown, "0.01")).expect("compiles");
    let refused = native_ability(&ir).expect_err("native code refuses a compound assignment to a field by name");
    assert!(refused.to_string().contains("place assignment"), "{refused}");
}

/// A call with a ruled parameter is stopped before the callee runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_with_a_ruled_parameter_is_checked_when_it_starts() {
    let body = "agent charge(amount: Decimal where between(0.30, 999.99)) -> String:\n    return \"charged \" + amount.to_string()\n\nagent main(text: String) -> String:\n    return charge(amount_of(text))\n";
    assert_eq!(run(body, "0.30").await, Ok("charged 0.30".into()));
    assert_eq!(run(body, "999.99").await, Ok("charged 999.99".into()));
    for outside in ["0.29", "999.991"] {
        let stopped = run(body, outside).await.unwrap_err();
        stopped_with(&stopped, &format!("`amount` is {outside}, outside `between(0.30, 999.99)`, in this call to `charge`"));
    }
}

/// Text read with `from_json` is held to the range by the one check a
/// request's body is, in words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn from_json_refuses_an_amount_outside_the_range() {
    let body = "agent main(text: String) -> String:\n    return match Invoice.from_json(\"{\\\"customer\\\":\\\"ana\\\",\\\"amount\\\":\\\"\" + text + \"\\\",\\\"tip\\\":\\\"0\\\"}\"):\n        Ok(invoice) -> \"read \" + invoice.amount.to_string()\n        Err(problem) -> problem.path + \": expected \" + problem.expected + \", found \" + problem.found\n";
    assert_eq!(run(body, "0.01").await, Ok("read 0.01".into()));
    assert_eq!(run(body, "100000.00").await, Ok("read 100000.00".into()));
    for outside in ["0.009", "100000.01"] {
        let refused = run(body, outside).await.expect("a refusal is an answer, not a stop");
        assert!(refused.contains("amount") && refused.ends_with(&format!(": expected a number between 0.01 and 100000, found \"{outside}\"")), "{refused}");
    }
}

fn ledger(settings: &str) -> String {
    format!(
        "database ledger:\n{settings}\n\ntable Payment:\n    key id: Int numbered\n    amount: Decimal where between(0.01, 100000)\n\ntable Receipt:\n    key id: Int\n    amount: Decimal where between(0.01, 100000)\n{AMOUNT}\n\
         agent paid(text: String) -> String:\n    payment = Payment.add(amount_of(text))\n    return \"payment \" + payment.id.to_string() + \" of \" + payment.amount.to_string()\n\n\
         agent kept(id: Int, text: String) -> String:\n    return match Receipt.insert(Receipt(id, amount_of(text))):\n        Ok(receipt) -> \"kept \" + receipt.amount.to_string()\n        Err(_) -> \"taken\"\n\n\
         agent total() -> String:\n    sum: Decimal = 0\n    for payment in Payment.where(fn (p) -> p.id > 0):\n        sum = sum + payment.amount\n    for receipt in Receipt.where(fn (r) -> r.id > 0):\n        sum = sum + receipt.amount\n    return sum.to_string()\n"
    )
}

/// The steps the table test takes, each its own `main`, in order: what
/// each calls, and what it answers or the sentence it stops with.
fn ledger_steps() -> Vec<(String, Result<String, String>)> {
    let mut steps = vec![
        ("paid(\"0.01\")".to_string(), Ok("payment 1 of 0.01".to_string())),
        ("paid(\"100000.00\")".to_string(), Ok("payment 2 of 100000.00".to_string())),
    ];
    for outside in ["0.009", "100000.01"] {
        steps.push((format!("paid(\"{outside}\")"), Err(format!("`Payment.amount` must be between(0.01, 100000), but this value is {outside}"))));
        steps.push((format!("kept(9, \"{outside}\")"), Err(format!("`Receipt.amount` must be between(0.01, 100000), but this value is {outside}"))));
    }
    steps.push(("kept(9, \"19.90\")".to_string(), Ok("kept 19.90".to_string())));
    steps.push(("total()".to_string(), Ok("100019.91".to_string())));
    steps
}

/// A row written to a ruled column holds the rule however it is written,
/// on both engines, and nothing out of range is stored: the total counts
/// only the rows inside the range. Each engine has its own database.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_table_write_outside_the_columns_range_is_refused() {
    for database in TestDatabase::every_engine().await {
        let source = ledger(&database.settings());
        database.create_tables(&source).await;
        for (call, expected) in ledger_steps() {
            let step = format!("{source}\nagent main() -> String:\n    return {call}\n");
            let answer = interpreted(&step).await;
            match &expected {
                Ok(text) => assert_eq!(answer.as_deref(), Ok(text.as_str()), "{call} on the interpreter, {}", database.label()),
                Err(sentence) => assert!(answer.as_ref().is_err_and(|stop| stop.contains(sentence.as_str())), "{call} on the interpreter, {}: {answer:?}", database.label()),
            }
        }
        database.finish().await;
    }
    for database in TestDatabase::every_engine().await {
        let source = ledger(&database.settings());
        database.create_tables(&source).await;
        for (call, expected) in ledger_steps() {
            let step = format!("{source}\nagent main() -> String:\n    return {call}\n");
            let answer = built(&step);
            match &expected {
                Ok(text) => assert_eq!(answer.as_deref(), Ok(text.as_str()), "{call} built, {}", database.label()),
                Err(sentence) => assert!(answer.as_ref().is_err_and(|stop| stop.contains(sentence.as_str())), "{call} built, {}: {answer:?}", database.label()),
            }
        }
        database.finish().await;
    }
}

/// A stored row that breaks the column's range was written outside this
/// program; reading it is refused on both engines, never handed on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_amount_outside_the_range_is_refused_when_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let database = dir.path().join("ledger.sqlite").to_string_lossy().replace('\\', "/");
    let source = format!(
        "database ledger:\n    engine: sqlite\n    location: \"{database}\"\n\ntable Payment:\n    key id: Int\n    amount: Decimal where between(0.01, 100000)\n\nagent main() -> String:\n    return match Payment.get(1):\n        Some(row) -> row.amount.to_string()\n        None -> \"none\"\n"
    );
    let connection = rusqlite::Connection::open(&database).expect("open");
    connection
        .execute_batch("CREATE TABLE \"Payment\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"amount\" TEXT NOT NULL, \"revision\" INTEGER NOT NULL);\n INSERT INTO \"Payment\" VALUES (1, '100000.01', 1);")
        .expect("seed a row written outside the program");
    drop(connection);
    let stop = both_engines(&source).await.unwrap_err();
    stopped_with(&stop, "a stored `Payment` row breaks `Payment.amount` must be between(0.01, 100000)");
    let (_, built) = stop.split_once("\n--- built ---\n").unwrap();
    assert!(built.contains("100000.01"), "{built}");
}
