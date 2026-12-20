//! `between(low, high)` holds a `Decimal` to a range, as it holds an
//! `Int` (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 1).
//!
//! These tests run on the interpreter: a value at each bound passes and
//! one step past each is refused, compared by its digits, wherever the
//! value is made: a record built or updated, a field assigned, a call
//! with a ruled parameter, a table row written or read back, and text
//! read with `from_json`. A built program refuses the rule by name until
//! native code checks it; the tests that run one program on both engines
//! come with that check.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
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

async fn run(body: &str, text: &str) -> Result<String, String> {
    let ir = compile_to_ir(&format!("{TYPES}{AMOUNT}\n{body}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    match run_ir_with_runtime(&ir, Some("main"), vec![Value::String(text.into())], &Runtime::builder().build()).await {
        Ok(Value::String(answer)) => Ok(answer.to_string()),
        Ok(other) => panic!("expected text, got {other:?}"),
        Err(error) => Err(error.to_string()),
    }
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
        assert!(stopped.contains(&format!("`Invoice.amount` must be between(0.01, 100000), but this value is {outside}")), "{outside}: {stopped}");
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
    assert!(over.contains("`Invoice.tip` must be between(0, 50), but this value is 50.01"), "{over}");
    let under = run(body, "-0.01").await.unwrap_err();
    assert!(under.contains("`Invoice.tip` must be between(0, 50), but this value is -0.01"), "{under}");
}

/// A record update, a field assignment and arithmetic that carries a
/// field out of its range are refused as a new record is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_update_and_a_field_assignment_are_checked_too() {
    let update = "agent main(text: String) -> String:\n    base = Invoice(\"ana\", 10, 0)\n    changed = Invoice { amount: amount_of(text), ..base }\n    return changed.amount.to_string()\n";
    assert_eq!(run(update, "100000.00").await, Ok("100000.00".into()));
    let stopped = run(update, "100000.01").await.unwrap_err();
    assert!(stopped.contains("`Invoice.amount` must be between(0.01, 100000), but this value is 100000.01"), "{stopped}");

    let assigned = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 10, 0)\n    invoice.amount = amount_of(text)\n    return invoice.amount.to_string()\n";
    assert_eq!(run(assigned, "0.01").await, Ok("0.01".into()));
    let stopped = run(assigned, "0.009").await.unwrap_err();
    assert!(stopped.contains("`Invoice.amount` must be between(0.01, 100000), but this value is 0.009"), "{stopped}");

    let grown = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 99999.99, 0)\n    invoice.amount += amount_of(text)\n    return invoice.amount.to_string()\n";
    assert_eq!(run(grown, "0.01").await, Ok("100000.00".into()));
    let stopped = run(grown, "0.02").await.unwrap_err();
    assert!(stopped.contains("but this value is 100000.01"), "{stopped}");
}

/// A call with a ruled parameter is stopped before the callee runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_with_a_ruled_parameter_is_checked_when_it_starts() {
    let body = "agent charge(amount: Decimal where between(0.30, 999.99)) -> String:\n    return \"charged \" + amount.to_string()\n\nagent main(text: String) -> String:\n    return charge(amount_of(text))\n";
    assert_eq!(run(body, "0.30").await, Ok("charged 0.30".into()));
    assert_eq!(run(body, "999.99").await, Ok("charged 999.99".into()));
    for outside in ["0.29", "999.991"] {
        let stopped = run(body, outside).await.unwrap_err();
        assert!(stopped.contains(&format!("`amount` is {outside}, outside `between(0.30, 999.99)`, in this call to `charge`")), "{outside}: {stopped}");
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

/// A row written to a ruled column holds the rule however it is written,
/// and nothing out of range is stored: the rows that remain are the ones
/// inside the range.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_table_write_outside_the_columns_range_is_refused() {
    for database in TestDatabase::every_engine().await {
        let source = ledger(&database.settings());
        database.create_tables(&source).await;
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let runtime = Runtime::builder().build();
        let call = |agent: &'static str, args: Vec<Value>| {
            let (ir, runtime) = (&ir, &runtime);
            async move {
                match run_ir_with_runtime(ir, Some(agent), args, runtime).await {
                    Ok(Value::String(answer)) => Ok(answer.to_string()),
                    Ok(other) => panic!("expected text, got {other:?}"),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        let text = |text: &str| Value::String(text.into());
        assert_eq!(call("paid", vec![text("0.01")]).await, Ok("payment 1 of 0.01".into()), "on {}", database.label());
        assert_eq!(call("paid", vec![text("100000.00")]).await, Ok("payment 2 of 100000.00".into()), "on {}", database.label());
        for outside in ["0.009", "100000.01"] {
            let added = call("paid", vec![text(outside)]).await.unwrap_err();
            assert!(added.contains(&format!("`Payment.amount` must be between(0.01, 100000), but this value is {outside}")), "on {}: {added}", database.label());
            let inserted = call("kept", vec![Value::Int(9), text(outside)]).await.unwrap_err();
            assert!(inserted.contains(&format!("`Receipt.amount` must be between(0.01, 100000), but this value is {outside}")), "on {}: {inserted}", database.label());
        }
        assert_eq!(call("kept", vec![Value::Int(9), text("19.90")]).await, Ok("kept 19.90".into()), "on {}", database.label());
        assert_eq!(call("total", vec![]).await, Ok("100019.91".into()), "only rows inside the range were stored, on {}", database.label());
        database.finish().await;
    }
}

/// A stored row that breaks the column's range was written outside this
/// program; reading it is refused, never handed on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_amount_outside_the_range_is_refused_when_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let database = dir.path().join("ledger.sqlite").to_string_lossy().replace('\\', "/");
    let source = format!(
        "database ledger:\n    engine: sqlite\n    location: \"{database}\"\n\ntable Payment:\n    key id: Int\n    amount: Decimal where between(0.01, 100000)\n\nagent main() -> String:\n    return match Payment.get(1):\n        Some(row) -> row.amount.to_string()\n        None -> \"none\"\n"
    );
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let connection = rusqlite::Connection::open(&database).expect("open");
    connection
        .execute_batch("CREATE TABLE \"Payment\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"amount\" TEXT NOT NULL, \"revision\" INTEGER NOT NULL);\n INSERT INTO \"Payment\" VALUES (1, '100000.01', 1);")
        .expect("seed a row written outside the program");
    drop(connection);
    let error = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.unwrap_err().to_string();
    assert!(error.contains("a stored `Payment` row breaks `Payment.amount` must be between(0.01, 100000)") && error.contains("100000.01"), "{error}");
}
