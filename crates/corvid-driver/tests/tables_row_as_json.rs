//! A row as its record's public JSON agrees with the interpreter.
//!
//! A built program will hand the runtime a record as public JSON and get
//! a stored row back the same way (`corvid_runtime::tables::row_from_json`
//! and `json_from_row`). The interpreter still turns its own values into
//! column values directly. Two ways to store one row is a place for them
//! to drift, so this holds them together: for a table with every kind of
//! column that crosses as JSON, what the interpreter stored is exactly
//! what the JSON path would store, and what the JSON path reads is
//! exactly the row the program got.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::db::DbValue;
use corvid_runtime::tables::{json_from_row, row_from_json, DeclaredTable};
use corvid_runtime::Runtime;
use corvid_vm::{encode_public_json, Value};
use std::collections::HashMap;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

fn program(settings: &str) -> String {
    format!(
        r#"
database ledger:
{settings}

type Address:
    city: String
    floor: Int

table Invoice:
    key number: Int
    customer: String
    paid: Bool
    weight: Float
    note: Option<String>
    tags: List<String>
    office_at: Option<Address>
    total: Decimal
    issued: Instant
    terms: Duration
    currency: Currency
    office: TimeZone
    locale: Locale
    signed: Option<ZonedTime>

fn at(text: String) -> Instant:
    return match text.parse_instant():
        Ok(instant) -> instant
        Err(_) -> Instant.from_epoch_milliseconds(0)

fn span(text: String) -> Duration:
    return match text.parse_duration():
        Ok(duration) -> duration
        Err(_) -> at("1970-01-01T00:00:00Z") - at("1970-01-01T00:00:00Z")

agent full() -> Option<Invoice>:
    eur: Currency = "EUR"
    berlin: TimeZone = "Europe/Berlin"
    british: Locale = "en-GB"
    issued = at("2026-07-11T08:30:00.5Z")
    row = Invoice(1, "Anna", true, 2.5, Some("urgent"), ["a", "b"], Some(Address("Berlin", 3)), 19.90, issued, span("PT1H30M"), eur, berlin, british, Some(issued.in_zone(berlin)))
    return match Invoice.insert(row):
        Ok(stored) -> Invoice.get(stored.number)
        Err(_) -> None

agent bare() -> Option<Invoice>:
    gbp: Currency = "GBP"
    london: TimeZone = "Europe/London"
    british: Locale = "en-GB"
    none_signed: Option<ZonedTime> = None
    none_note: Option<String> = None
    none_office: Option<Address> = None
    row = Invoice(2, "", false, 0.0, none_note, [], none_office, 10, at("2026-07-11T08:30:00.000000001Z"), span("-PT1S"), gbp, london, british, none_signed)
    return match Invoice.insert(row):
        Ok(stored) -> Invoice.get(stored.number)
        Err(_) -> None
"#
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_json_path_stores_and_reads_what_the_interpreter_does() {
    for database in TestDatabase::every_engine().await {
        let on = database.label();
        let source = program(&database.settings());
        database.create_tables(&source).await;
        let runtime = Runtime::builder().build();
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let types_by_id: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        let tables = corvid_driver::program_tables(&ir, &source, std::path::Path::new("main.cor"));
        let table = tables.iter().find(|table| table.name == "Invoice").expect("the Invoice table");
        let record = ir.types.iter().find(|ty| ty.id == table.def_id).expect("its record");
        let declared = DeclaredTable::from_ir(table, record);

        for (agent, number) in [("full", 1), ("bare", 2)] {
            // The row as the program got it, as public JSON.
            let returned = run_ir_with_runtime(&ir, Some(agent), vec![], &runtime).await.unwrap_or_else(|e| panic!("{agent} runs on {on}: {e:?}"));
            let returns = &ir.agents.iter().find(|a| a.name == agent).expect("the agent").return_ty;
            assert!(matches!(returned, Value::OptionSome(_)), "{agent} stored and read its row on {on}: {returned:?}");
            let as_the_program_got_it = encode_public_json(&returned, returns, &types_by_id).expect("the row as public JSON");

            // The row as the interpreter stored it.
            let target = declared.target(None).expect("the table on its engine");
            let stored = runtime.table_get(&target, vec![DbValue::Integer(number)]).await.expect("the database answers").expect("the row is there");

            // Reading: the JSON path gives the row the program got.
            // A failure names the agent and the engine and stops there: what a
            // row holds does not belong in a test's output.
            let Ok(read) = json_from_row(&declared, stored.clone()) else { panic!("{agent}'s row did not read as JSON on {on}") };
            assert_eq!(read, as_the_program_got_it, "{agent} read through JSON on {on}");

            // Writing: the JSON path would store what the interpreter stored.
            let Ok(written) = row_from_json(&declared, &as_the_program_got_it) else { panic!("{agent}'s row was not written from JSON on {on}") };
            assert_eq!(written, as_stored_from_json(&stored), "{agent} written from JSON on {on}");
        }
    }
}

/// A row read from the database, with each value as a write gives it. An
/// engine may give a `Bool` back as an integer, and a whole `Float` as an
/// integer; a write of the same row gives the declared kind. PostgreSQL
/// keeps a list or record column as `jsonb`, which gives its text back
/// with a space after each `,` and `:`; a write gives it without them.
fn as_stored_from_json(stored: &[DbValue]) -> Vec<DbValue> {
    // Columns: number, customer, paid, weight, priority, tags, address, ...
    stored
        .iter()
        .enumerate()
        .map(|(at, value)| match (at, value) {
            (2, DbValue::Integer(n)) => DbValue::Bool(*n != 0),
            (3, DbValue::Integer(n)) => DbValue::Float(*n as f64),
            (5 | 6, DbValue::Text(json)) => {
                let parsed: serde_json::Value = serde_json::from_str(json).expect("a list or record column holds JSON");
                DbValue::Text(parsed.to_string())
            }
            (_, value) => value.clone(),
        })
        .collect()
}
