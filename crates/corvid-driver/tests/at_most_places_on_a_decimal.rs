//! `at_most_places(n)` holds a `Decimal` to a number of digits after the
//! point, alone or joined to a range with `and`
//! (`docs/proposals/an-amount-the-page-cannot-show.md`, slice 2).
//!
//! Places are counted as written: `12.5` and `1.50` pass
//! `at_most_places(2)`, and `1.005` and `1.500` do not, wherever the value
//! is made: a record built or updated, a field assigned, a call with a
//! ruled parameter, a table row written or a stored one read back, and
//! text read with `from_json`. Joined to a range, a value that breaks either, or both, is
//! refused with the one rule named.
//!
//! Each case is written once and run on the interpreter and on both
//! engines, the built binary answering or stopping as the interpreter
//! does. Native code does not check this rule yet and refuses to build a
//! program whose code makes a value it holds, so those cases are ignored
//! on both engines until it does; the cases that only read what arrives
//! from outside go through the decoder both engines share, and run on
//! both now.
//!
//! What is missing for the ignored cases: an arm for
//! `(Refinement::AtMostPlaces, Type::Decimal)` in native code's
//! `emit_refinement_check`. When it lands, the `#[ignore]` lines and the
//! `_on_the_interpreter` tests go, with
//! `corvid-driver/src/rules_awaiting_native.rs`.

#[path = "support/both_engines.rs"]
mod engines;
use engines::{both_engines, built, interpreted, stopped_with};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// Where a case runs.
#[derive(Clone, Copy)]
enum On {
    Interpreter,
    BothEngines,
}

impl On {
    /// `source` where the case runs: its answer, or what it stopped with.
    async fn run(self, source: &str) -> Result<String, String> {
        match self {
            On::Interpreter => interpreted(source).await,
            On::BothEngines => both_engines(source).await,
        }
    }

    /// `sentence` is what the run stopped with, on each engine it ran on.
    #[track_caller]
    fn stopped_with(self, stop: &str, sentence: &str) {
        match self {
            On::Interpreter => assert!(stop.contains(sentence), "the interpreter: {stop}\nexpected: {sentence}"),
            On::BothEngines => stopped_with(stop, sentence),
        }
    }
}

const TYPES: &str = "
type Money = Decimal

type Price:
    amount: Decimal where at_most_places(2)
    units: Money where at_most_places(0)

type Invoice:
    customer: String
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
    fee: Decimal where at_most_places(2) and between(0, 50)
";

/// Reads `text` as the amount, so the value is computed and not a
/// constant the compiler would check itself.
const AMOUNT: &str = "
fn amount_of(text: String) -> Decimal:
    return match text.parse_decimal():
        Ok(amount) -> amount
        Err(why) -> -1
";

/// `body`, whose `main` takes the amount as text, as a whole program whose
/// `main` hands it `text`.
fn program(body: &str, text: &str) -> String {
    let body = body.replace("agent main(text: String) -> String:", "agent answer(text: String) -> String:");
    format!("{TYPES}{AMOUNT}\n{body}\nagent main() -> String:\n    return answer(\"{text}\")\n")
}

/// Places are counted as written where a record is built: a whole number,
/// one place and two pass two places, a negative amount among them, and
/// three do not, `1.500` included. With no places allowed, a point is one
/// too many.
async fn places_are_counted_as_written(on: On) {
    let two = "agent main(text: String) -> String:\n    return Price(amount_of(text), 1).amount.to_string()\n";
    for inside in ["12.5", "1.50", "0", "7", "-3.25", "0.00"] {
        assert_eq!(on.run(&program(two, inside)).await, Ok(inside.to_string()));
    }
    for outside in ["1.005", "1.500", "0.000", "-0.001"] {
        let stopped = on.run(&program(two, outside)).await.unwrap_err();
        on.stopped_with(&stopped, &format!("`Price.amount` must be at_most_places(2), but this value is {outside}"));
    }
    let none = "agent main(text: String) -> String:\n    return Price(1, amount_of(text)).units.to_string()\n";
    for inside in ["0", "7", "-3", "100000"] {
        assert_eq!(on.run(&program(none, inside)).await, Ok(inside.to_string()));
    }
    for outside in ["7.0", "0.5", "-3.00"] {
        let stopped = on.run(&program(none, outside)).await.unwrap_err();
        on.stopped_with(&stopped, &format!("`Price.units` must be at_most_places(0), but this value is {outside}"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn places_are_counted_as_written_on_the_interpreter() {
    places_are_counted_as_written(On::Interpreter).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "native code does not check `at_most_places` yet"]
async fn places_are_counted_as_written_on_both_engines() {
    places_are_counted_as_written(On::BothEngines).await;
}

/// Joined to a range, both hold, whichever was written first. A value in
/// range with too many places, one with the right places out of range and
/// one that breaks both are each refused, and each is told the one rule,
/// the range first.
async fn a_range_and_places_hold_together(on: On) {
    let amount = "agent main(text: String) -> String:\n    return Invoice(\"ana\", amount_of(text), 0).amount.to_string()\n";
    for inside in ["0.01", "19.9", "19.90", "100000", "100000.00"] {
        assert_eq!(on.run(&program(amount, inside)).await, Ok(inside.to_string()));
    }
    for outside in ["1.005", "0.010", "100000.01", "0.00", "0.001", "100000.001"] {
        let stopped = on.run(&program(amount, outside)).await.unwrap_err();
        on.stopped_with(&stopped, &format!("`Invoice.amount` must be between(0.01, 100000) and at_most_places(2), but this value is {outside}"));
    }
    let fee = "agent main(text: String) -> String:\n    return Invoice(\"ana\", 1, amount_of(text)).fee.to_string()\n";
    assert_eq!(on.run(&program(fee, "50.00")).await, Ok("50.00".into()));
    for outside in ["50.01", "1.005", "-0.001"] {
        let stopped = on.run(&program(fee, outside)).await.unwrap_err();
        on.stopped_with(&stopped, &format!("`Invoice.fee` must be between(0, 50) and at_most_places(2), but this value is {outside}"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_range_and_places_hold_together_on_the_interpreter() {
    a_range_and_places_hold_together(On::Interpreter).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "native code does not check `at_most_places` yet"]
async fn a_range_and_places_hold_together_on_both_engines() {
    a_range_and_places_hold_together(On::BothEngines).await;
}

/// A record update, a field assignment and arithmetic that gives a field
/// more places than it may have are refused as a new record is. A product
/// has the places of both its numbers: `10.00 * 1.5` is `15.000`.
async fn a_record_update_and_a_field_assignment_are_checked_too(on: On) {
    let said = |value: &str| format!("`Invoice.amount` must be between(0.01, 100000) and at_most_places(2), but this value is {value}");
    let update = "agent main(text: String) -> String:\n    base = Invoice(\"ana\", 10, 0)\n    changed = Invoice { amount: amount_of(text), ..base }\n    return changed.amount.to_string()\n";
    assert_eq!(on.run(&program(update, "12.5")).await, Ok("12.5".into()));
    let stopped = on.run(&program(update, "1.500")).await.unwrap_err();
    on.stopped_with(&stopped, &said("1.500"));

    let assigned = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 10, 0)\n    invoice.amount = amount_of(text)\n    return invoice.amount.to_string()\n";
    assert_eq!(on.run(&program(assigned, "1.50")).await, Ok("1.50".into()));
    let stopped = on.run(&program(assigned, "1.005")).await.unwrap_err();
    on.stopped_with(&stopped, &said("1.005"));

    let multiplied = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 10.00, 0)\n    invoice.amount = invoice.amount * amount_of(text)\n    return invoice.amount.to_string()\n";
    assert_eq!(on.run(&program(multiplied, "2")).await, Ok("20.00".into()));
    let stopped = on.run(&program(multiplied, "1.5")).await.unwrap_err();
    on.stopped_with(&stopped, &said("15.000"));
    // Rounded to the places the field has, the same product is kept.
    let rounded = "agent main(text: String) -> String:\n    invoice = Invoice(\"ana\", 10.00, 0)\n    invoice.amount = (invoice.amount * amount_of(text)).round_half_even(2)\n    return invoice.amount.to_string()\n";
    assert_eq!(on.run(&program(rounded, "1.5")).await, Ok("15.00".into()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_update_and_a_field_assignment_are_checked_too_on_the_interpreter() {
    a_record_update_and_a_field_assignment_are_checked_too(On::Interpreter).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "native code does not check `at_most_places` yet"]
async fn a_record_update_and_a_field_assignment_are_checked_too_on_both_engines() {
    a_record_update_and_a_field_assignment_are_checked_too(On::BothEngines).await;
}

/// A call with a ruled parameter is stopped before the callee runs.
async fn a_call_with_a_ruled_parameter_is_checked_when_it_starts(on: On) {
    let body = "agent charge(amount: Decimal where at_most_places(2) and between(0.30, 999.99)) -> String:\n    return \"charged \" + amount.to_string()\n\nagent count(units: Decimal where at_most_places(0)) -> String:\n    return \"counted \" + units.to_string()\n\nagent main(text: String) -> String:\n    return charge(amount_of(text))\n";
    assert_eq!(on.run(&program(body, "0.30")).await, Ok("charged 0.30".into()));
    assert_eq!(on.run(&program(body, "12.5")).await, Ok("charged 12.5".into()));
    for outside in ["1.005", "1.500", "0.29", "999.991"] {
        let stopped = on.run(&program(body, outside)).await.unwrap_err();
        on.stopped_with(&stopped, &format!("`amount` is {outside}, outside `between(0.30, 999.99) and at_most_places(2)`, in this call to `charge`"));
    }
    let whole = body.replace("return charge(amount_of(text))", "return count(amount_of(text))");
    assert_eq!(on.run(&program(&whole, "7")).await, Ok("counted 7".into()));
    let stopped = on.run(&program(&whole, "7.0")).await.unwrap_err();
    on.stopped_with(&stopped, "`units` is 7.0, outside `at_most_places(0)`, in this call to `count`");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_with_a_ruled_parameter_is_checked_when_it_starts_on_the_interpreter() {
    a_call_with_a_ruled_parameter_is_checked_when_it_starts(On::Interpreter).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "native code does not check `at_most_places` yet"]
async fn a_call_with_a_ruled_parameter_is_checked_when_it_starts_on_both_engines() {
    a_call_with_a_ruled_parameter_is_checked_when_it_starts(On::BothEngines).await;
}

/// Text read with `from_json` is held to the places by the one check a
/// request's body is, in words, on both engines: nothing here is made in
/// code, so a built program reads it through the decoder it shares with
/// the interpreter.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn from_json_refuses_an_amount_with_too_many_places_on_both_engines() {
    let source = |text: &str| {
        format!(
            "type Quote:\n    amount: Decimal where between(0.01, 100000) and at_most_places(2)\n    units: Decimal where at_most_places(0)\n\n\
             agent read(text: String) -> String:\n    return match Quote.from_json(\"{{\\\"amount\\\":\\\"\" + text + \"\\\",\\\"units\\\":\\\"3\\\"}}\"):\n        Ok(quote) -> \"read \" + quote.amount.to_string()\n        Err(problem) -> problem.path + \": expected \" + problem.expected + \", found \" + problem.found\n\n\
             agent main() -> String:\n    return read(\"{text}\")\n"
        )
    };
    for inside in ["0.01", "12.5", "1.50", "100000.00"] {
        assert_eq!(both_engines(&source(inside)).await, Ok(format!("read {inside}")));
    }
    for outside in ["1.005", "1.500", "100000.01", "0.001"] {
        let refused = both_engines(&source(outside)).await.expect("a refusal is an answer, not a stop");
        assert!(
            refused.contains("amount") && refused.ends_with(&format!(": expected a number between 0.01 and 100000 with at most 2 decimal places, found \"{outside}\"")),
            "{refused}"
        );
    }
}

fn ledger(settings: &str) -> String {
    format!(
        "database ledger:\n{settings}\n\ntable Payment:\n    key id: Int numbered\n    amount: Decimal where between(0.01, 100000) and at_most_places(2)\n\ntable Receipt:\n    key id: Int\n    amount: Decimal where at_most_places(2)\n{AMOUNT}\n\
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
        ("paid(\"12.5\")".to_string(), Ok("payment 2 of 12.5".to_string())),
    ];
    for outside in ["1.005", "1.500", "100000.01"] {
        steps.push((format!("paid(\"{outside}\")"), Err(format!("`Payment.amount` must be between(0.01, 100000) and at_most_places(2), but this value is {outside}"))));
    }
    for outside in ["1.005", "1.500"] {
        steps.push((format!("kept(9, \"{outside}\")"), Err(format!("`Receipt.amount` must be at_most_places(2), but this value is {outside}"))));
    }
    steps.push(("kept(9, \"19.90\")".to_string(), Ok("kept 19.90".to_string())));
    // Only the rows the rule admits were stored.
    steps.push(("total()".to_string(), Ok("32.41".to_string())));
    steps
}

/// The table's steps where each engine has its own database: a row
/// written to a ruled column holds the rule however it is written, and
/// nothing with too many places is stored.
async fn a_table_write_with_too_many_places_is_refused(on: On) {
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
    let On::BothEngines = on else { return };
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_table_write_with_too_many_places_is_refused_on_the_interpreter() {
    a_table_write_with_too_many_places_is_refused(On::Interpreter).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "native code does not check `at_most_places` yet"]
async fn a_table_write_with_too_many_places_is_refused_on_both_engines() {
    a_table_write_with_too_many_places_is_refused(On::BothEngines).await;
}

/// A stored row that breaks the column's rule was written outside this
/// program; reading it is refused on both engines, never handed on.
/// `1.500` is the number `1.5` stored with three places. The program
/// writes no row, so a built program reads it through the decoder it
/// shares with the interpreter.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stored_amount_with_too_many_places_is_refused_when_read_on_both_engines() {
    let on = On::BothEngines;
    let dir = tempfile::tempdir().expect("tempdir");
    let database = dir.path().join("ledger.sqlite").to_string_lossy().replace('\\', "/");
    let source = format!(
        "database ledger:\n    engine: sqlite\n    location: \"{database}\"\n\ntable Payment:\n    key id: Int\n    amount: Decimal where between(0.01, 100000) and at_most_places(2)\n\nagent main() -> String:\n    return match Payment.get(1):\n        Some(row) -> row.amount.to_string()\n        None -> \"none\"\n"
    );
    let connection = rusqlite::Connection::open(&database).expect("open");
    connection
        .execute_batch("CREATE TABLE \"Payment\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"amount\" TEXT NOT NULL, \"revision\" INTEGER NOT NULL);\n INSERT INTO \"Payment\" VALUES (1, '1.500', 1);")
        .expect("seed a row written outside the program");
    drop(connection);
    let stop = on.run(&source).await.unwrap_err();
    on.stopped_with(&stop, "a stored `Payment` row breaks `Payment.amount` must be between(0.01, 100000) and at_most_places(2)");
    let (interpreted, built) = stop.split_once("\n--- built ---\n").expect("a stop from both engines");
    assert!(interpreted.contains("1.500") && built.contains("1.500"), "{stop}");
}
