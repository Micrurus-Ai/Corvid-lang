//! A row as the record's public JSON, and back.
//!
//! A built program hands the runtime a record as its public JSON, the
//! form it already uses for actions and routes, and gets a stored row
//! back the same way. This is the one place that says how each field's
//! JSON becomes the value its column stores: a `Decimal` as exact text,
//! a `Duration` as its nanoseconds, an `Instant` as text that sorts in
//! time order, `Bytes` as the bytes. A field is found by its name in the
//! JSON, which `@json(key: ...)` may give it, and stored under its column's.
//!
//! Two kinds do not cross here. A sealed `Secret` has no public JSON,
//! and an embedding is stored with its model's identity; each is named
//! in the refusal.

use corvid_public_json::text_scalar::{self, TextScalar};
use corvid_types::Type;
use serde_json::Value as J;

use super::row_bridge::RowBridge;
use super::{parse_zoned_time_column_text, zoned_time_column_text, ColumnKind, DeclaredTable, Row};
use crate::db::DbValue;

/// The value a column of `kind` stores for a field whose public JSON is
/// `json`. `nullable` is whether the field is an `Option`.
pub fn column_from_json(kind: ColumnKind, nullable: bool, json: &J) -> Result<DbValue, String> {
    // Any other type is stored as its JSON text, an absent one as the
    // text `null`: the column holds what the public mapping reads back.
    if kind == ColumnKind::Json {
        return serde_json::to_string(json).map(DbValue::Text).map_err(|e| e.to_string());
    }
    if nullable && json.is_null() {
        return Ok(DbValue::Null);
    }
    // The refusal says what kind of value came, never the value: a row's
    // contents do not belong in an error that may be logged or shown.
    let found = || format!("{} where the column holds {}", kind_of(json), kind.type_name());
    Ok(match kind {
        ColumnKind::Integer => DbValue::Integer(json.as_i64().ok_or_else(found)?),
        ColumnKind::Real => DbValue::Float(json.as_f64().ok_or_else(found)?),
        ColumnKind::Text => DbValue::Text(json.as_str().ok_or_else(found)?.to_string()),
        ColumnKind::Boolean => DbValue::Bool(json.as_bool().ok_or_else(found)?),
        ColumnKind::Json => unreachable!("stored as its text above"),
        ColumnKind::Sealed => return Err("a `Secret` has no public JSON, so a sealed column is not written from one".into()),
        ColumnKind::Embedding { .. } => return Err("an embedding is stored with its model's identity, not written from JSON".into()),
        exact => {
            let text = json.as_str().ok_or_else(found)?;
            let ty = scalar_type(exact).ok_or_else(found)?;
            match text_scalar::parse(&ty, text).map_err(|problem| format!("{}: {problem}", found()))? {
                TextScalar::Duration(d) => DbValue::Text(d.nanoseconds().to_string()),
                TextScalar::Instant(i) => DbValue::Text(i.to_sortable_text()),
                TextScalar::ZonedTime(z) => DbValue::Text(zoned_time_column_text(&z)),
                TextScalar::Bytes(b) => DbValue::Bytes(b.as_slice().to_vec()),
                same_text => DbValue::Text(same_text.to_text()),
            }
        }
    })
}

/// What kind of JSON value this is, in a refusal's words.
fn kind_of(json: &J) -> &'static str {
    match json {
        J::Null => "nothing",
        J::Bool(_) => "a Bool",
        J::Number(_) => "a number",
        J::String(_) => "text",
        J::Array(_) => "a list",
        J::Object(_) => "a record",
    }
}

/// The public JSON of the field a column of `kind` stored as `column`.
pub fn json_from_column(kind: ColumnKind, nullable: bool, column: DbValue) -> Result<J, String> {
    if nullable && column == DbValue::Null {
        return Ok(J::Null);
    }
    let held = |column: &DbValue| format!("the database holds {column:?} where the declaration says {}", kind.type_name());
    Ok(match (kind, column) {
        (ColumnKind::Json, DbValue::Text(text)) => {
            serde_json::from_str(&text).map_err(|e| format!("the database holds `{text}` where JSON belongs: {e}"))?
        }
        (ColumnKind::Integer, DbValue::Integer(n)) => J::from(n),
        (ColumnKind::Real, DbValue::Float(f)) => J::from(f),
        (ColumnKind::Real, DbValue::Integer(n)) => J::from(n as f64),
        (ColumnKind::Text, DbValue::Text(s)) => J::from(s),
        (ColumnKind::Boolean, DbValue::Bool(b)) => J::from(b),
        // SQLite stores a Bool as an integer.
        (ColumnKind::Boolean, DbValue::Integer(n)) => J::from(n != 0),
        (ColumnKind::Bytes, DbValue::Bytes(bytes)) => J::from(TextScalar::Bytes(corvid_crypto::Bytes::from(bytes)).to_text()),
        (ColumnKind::Sealed, _) => return Err("a `Secret` has no public JSON, so a sealed column is not read as one".into()),
        (ColumnKind::Embedding { .. }, _) => return Err("an embedding is read with its model's identity, not as JSON".into()),
        (kind, DbValue::Text(text)) if kind.is_exact_text() => J::from(exact_text(kind, &text)?),
        (_, column) => return Err(held(&column)),
    })
}

/// What stops a run that reads a stored row breaking its record's rule:
/// a row written outside the program. `shown` is the value as the
/// refinement check shows it (`50`, `"ab"`, `a list of 3 items`). The
/// one sentence, whichever tier read the row.
pub fn stored_row_breaks_its_rule(record: &str, field: &str, rule: &str, shown: &str) -> String {
    format!("a stored `{record}` row breaks `{record}.{field}` must be {rule}: it holds {shown}")
}

/// The key's column values, from one public-JSON value per key field in
/// declaration order.
pub fn key_columns(table: &DeclaredTable, key: &[J]) -> Result<Vec<DbValue>, String> {
    if key.len() != table.keys.len() {
        return Err(format!("`{}.get` takes {} key values, and was given {}", table.name, table.keys.len(), key.len()));
    }
    table
        .keys
        .iter()
        .zip(key)
        .map(|(name, value)| {
            let at = table.columns.iter().position(|column| column == name).ok_or_else(|| format!("table `{}` has no key column `{name}`", table.name))?;
            column_from_json(table.kinds[at], table.nullable[at], value)
        })
        .collect()
}

/// A record's public JSON as the row `table` stores, in column order.
pub fn row_from_json(table: &DeclaredTable, record: &J) -> Result<Row, String> {
    bridged_row_from_json(table, record, None)
}

/// [`row_from_json`] for a built program's row, which crosses with
/// `bridge`: each `Secret` column sealed with its keyring to the row's
/// key, each embedding column stored with its model's identity. Without
/// it both are refused, as neither has public JSON.
pub(crate) fn bridged_row_from_json(table: &DeclaredTable, record: &J, bridge: Option<&RowBridge>) -> Result<Row, String> {
    let fields = record.as_object().ok_or_else(|| format!("a `{}` row is {record}, not a record", table.name))?;
    let sealing = bridge.and_then(|bridge| bridge.sealing.as_ref());
    let embeddings = bridge.and_then(|bridge| bridge.embeddings.as_ref());
    let row_key = match sealing {
        Some(_) => Some(table.live_key(record)?),
        None => None,
    };
    table
        .columns
        .iter()
        .zip(table.kinds.iter().zip(&table.nullable))
        .enumerate()
        .map(|(at, (column, (kind, nullable)))| {
            let name = table.json_name(column);
            let field = fields.get(name).ok_or_else(|| format!("a `{}` row has no `{name}`", table.name))?;
            match (kind, sealing, &row_key, embeddings) {
                (ColumnKind::Sealed, Some(sealing), Some(row_key), _) => sealing.seal(&table.name, column, row_key, *nullable, field),
                (ColumnKind::Embedding { .. }, _, _, Some(embeddings)) => embeddings.store(at, *kind, *nullable, field),
                _ => column_from_json(*kind, *nullable, field),
            }
            .map_err(|problem| format!("column `{column}` of table `{}`: {problem}", table.name))
        })
        .collect()
}

/// A stored row of `table` as its record's public JSON.
pub fn json_from_row(table: &DeclaredTable, row: Row) -> Result<J, String> {
    bridged_json_from_row(table, row, None)
}

/// [`json_from_row`] for a built program, with `bridge`: each `Secret`
/// column opened for the row's key, read first from its plain columns,
/// and each embedding column read back for its model.
pub(crate) fn bridged_json_from_row(table: &DeclaredTable, row: Row, bridge: Option<&RowBridge>) -> Result<J, String> {
    if row.len() != table.columns.len() {
        return Err(format!("a `{}` row has {} columns and the database gave {}", table.name, table.columns.len(), row.len()));
    }
    let sealing = bridge.and_then(|bridge| bridge.sealing.as_ref());
    let embeddings = bridge.and_then(|bridge| bridge.embeddings.as_ref());
    let named = |column: &str, problem: String| format!("column `{column}` of table `{}`: {problem}", table.name);
    let mut fields = serde_json::Map::with_capacity(row.len());
    let mut sealed_columns = Vec::new();
    for (at, ((column, value), (kind, nullable))) in table.columns.iter().zip(row).zip(table.kinds.iter().zip(&table.nullable)).enumerate() {
        if *kind == ColumnKind::Sealed && sealing.is_some() {
            sealed_columns.push((column, *nullable, value));
            continue;
        }
        let json = match (kind, embeddings) {
            (ColumnKind::Embedding { .. }, Some(embeddings)) => embeddings.read(at, *kind, *nullable, value),
            _ => json_from_column(*kind, *nullable, value),
        }
        .map_err(|problem| named(column, problem))?;
        fields.insert(table.json_name(column).to_string(), json);
    }
    if let Some(sealing) = sealing {
        let row_key = table.live_key(&J::Object(fields.clone()))?;
        for (column, nullable, value) in sealed_columns {
            let json = sealing.open(&table.name, column, &row_key, nullable, value).map_err(|problem| named(column, problem))?;
            fields.insert(table.json_name(column).to_string(), json);
        }
    }
    Ok(J::Object(fields))
}

/// The type whose canonical text a money or time column's JSON holds.
fn scalar_type(kind: ColumnKind) -> Option<Type> {
    Some(match kind {
        ColumnKind::Decimal => Type::Decimal,
        ColumnKind::Duration => Type::Duration,
        ColumnKind::Instant => Type::Instant,
        ColumnKind::ZonedTime => Type::ZonedTime,
        ColumnKind::TimeZone => Type::TimeZone,
        ColumnKind::Currency => Type::Currency,
        ColumnKind::Locale => Type::Locale,
        ColumnKind::Bytes => Type::Bytes,
        _ => return None,
    })
}

/// The canonical text of the money or time value a column stored as
/// `text`, read with each type's own parser.
fn exact_text(kind: ColumnKind, text: &str) -> Result<String, String> {
    let refused = |problem: String| format!("the database holds `{text}` where {} belongs: {problem}", kind.type_name());
    Ok(match kind {
        ColumnKind::Duration => {
            let nanoseconds = text.parse::<i128>().map_err(|e| refused(e.to_string()))?;
            corvid_time::Duration::from_nanoseconds(nanoseconds).map_err(|e| refused(e.to_string()))?.to_string()
        }
        ColumnKind::Instant => corvid_time::Instant::parse(text).map_err(|e| refused(e.to_string()))?.to_string(),
        ColumnKind::ZonedTime => parse_zoned_time_column_text(text).map_err(refused)?.to_string(),
        other => {
            let ty = scalar_type(other).ok_or_else(|| format!("{other:?} is not a money or time column"))?;
            text_scalar::parse(&ty, text).map_err(refused)?.to_text()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{column_from_json, json_from_column, json_from_row, row_from_json};
    use crate::db::DbValue;
    use crate::tables::{ColumnKind, DeclaredDatabase, DeclaredTable};
    use corvid_ast::DatabaseLocation;
    use serde_json::json;

    fn there_and_back(kind: ColumnKind, nullable: bool, written: serde_json::Value, stored: DbValue) {
        let column = column_from_json(kind, nullable, &written).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        assert_eq!(column, stored, "{kind:?} is stored");
        assert_eq!(json_from_column(kind, nullable, column).unwrap(), written, "{kind:?} reads back");
    }

    #[test]
    fn each_kind_is_stored_its_own_way_and_reads_back_as_written() {
        there_and_back(ColumnKind::Integer, false, json!(42), DbValue::Integer(42));
        there_and_back(ColumnKind::Real, false, json!(1.5), DbValue::Float(1.5));
        there_and_back(ColumnKind::Text, false, json!("Reading"), DbValue::Text("Reading".into()));
        there_and_back(ColumnKind::Boolean, false, json!(true), DbValue::Bool(true));
        there_and_back(ColumnKind::Json, false, json!({"tags": ["a", "b"]}), DbValue::Text(r#"{"tags":["a","b"]}"#.into()));
        there_and_back(ColumnKind::Decimal, false, json!("19.90"), DbValue::Text("19.90".into()));
        there_and_back(ColumnKind::TimeZone, false, json!("Europe/Berlin"), DbValue::Text("Europe/Berlin".into()));
        there_and_back(ColumnKind::Currency, false, json!("EUR"), DbValue::Text("EUR".into()));
        // An absent value of a plain kind is a null column; of a JSON kind, the text `null`.
        there_and_back(ColumnKind::Text, true, json!(null), DbValue::Null);
        there_and_back(ColumnKind::Json, true, json!(null), DbValue::Text("null".into()));
    }

    /// The kinds whose column is not the JSON text: each is stored the
    /// way its column compares, and reads back as the same JSON.
    #[test]
    fn a_time_or_bytes_column_is_not_its_json_text() {
        let stored = |kind, written: &str| {
            let column = column_from_json(kind, false, &json!(written)).unwrap();
            assert_eq!(json_from_column(kind, false, column.clone()).unwrap(), json!(written), "{kind:?}");
            column
        };
        let hour_and_a_half = corvid_time::Duration::from_nanoseconds(5_400_000_000_000).unwrap().to_string();
        assert_eq!(stored(ColumnKind::Duration, &hour_and_a_half), DbValue::Text("5400000000000".into()));
        let instant = corvid_time::Instant::parse("2026-03-29T01:30:00Z").unwrap();
        assert_eq!(stored(ColumnKind::Instant, &instant.to_string()), DbValue::Text(instant.to_sortable_text()));
        let bytes = corvid_crypto::Bytes::from(vec![0u8, 255, 16]);
        assert_eq!(stored(ColumnKind::Bytes, &bytes.to_base64_url()), DbValue::Bytes(vec![0, 255, 16]));
    }

    #[test]
    fn what_sqlite_gives_back_is_read() {
        assert_eq!(json_from_column(ColumnKind::Boolean, false, DbValue::Integer(1)).unwrap(), json!(true));
        assert_eq!(json_from_column(ColumnKind::Real, false, DbValue::Integer(2)).unwrap(), json!(2.0));
    }

    /// A refusal names the kind of value that came, and never the value.
    #[test]
    fn a_refusal_does_not_repeat_the_value_it_refused() {
        let said = column_from_json(ColumnKind::Integer, false, &json!("a customer's card number")).unwrap_err();
        assert!(!said.contains("card number"), "{said}");
        assert_eq!(column_from_json(ColumnKind::Text, false, &json!(null)).unwrap_err(), "nothing where the column holds String");
        assert_eq!(column_from_json(ColumnKind::Boolean, false, &json!([1])).unwrap_err(), "a list where the column holds Bool");
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_named() {
        assert_eq!(column_from_json(ColumnKind::Integer, false, &json!("seven")).unwrap_err(), "text where the column holds Int");
        assert!(column_from_json(ColumnKind::Decimal, false, &json!("a lot")).unwrap_err().starts_with("text where the column holds Decimal: "));
        assert_eq!(
            json_from_column(ColumnKind::Integer, false, DbValue::Text("seven".into())).unwrap_err(),
            "the database holds Text(\"seven\") where the declaration says Int"
        );
        assert!(column_from_json(ColumnKind::Sealed, false, &json!("x")).unwrap_err().contains("no public JSON"));
        assert!(json_from_column(ColumnKind::Embedding { dimension: 3 }, false, DbValue::Bytes(vec![])).unwrap_err().contains("model's identity"));
    }

    fn book() -> DeclaredTable {
        DeclaredTable {
            name: "Book".into(),
            keys: vec!["isbn".into()],
            columns: vec!["isbn".into(), "copies".into(), "note".into(), "revision".into()],
            kinds: vec![ColumnKind::Text, ColumnKind::Integer, ColumnKind::Text, ColumnKind::Integer],
            nullable: vec![false, false, true, false],
            unique: vec![],
            grounded: false,
            embedding_models: Vec::new(),
            json_names: Default::default(),
            database: DeclaredDatabase {
                name: "shelf".into(),
                engine: "sqlite".into(),
                location: DatabaseLocation::Path("shelf.db".into()),
                tls: None,
                connections: None,
                encryption_key_secret: None,
                encryption_previous_secret: None,
            },
        }
    }

    /// A field with a JSON name of its own is read and written under it, and
    /// stored under its column's name. A built program could not write such
    /// a row: "a `Book` row has no `note`".
    #[test]
    fn a_field_crosses_under_its_json_name() {
        let named = DeclaredTable { json_names: [("note".to_string(), "aboutThis".to_string())].into(), ..book() };
        let record = json!({"isbn": "978-0", "copies": 2, "aboutThis": "worn", "revision": 3});
        let row = row_from_json(&named, &record).unwrap();
        assert_eq!(row[2], DbValue::Text("worn".into()));
        assert_eq!(json_from_row(&named, row).unwrap(), record);
        let by_column = json!({"isbn": "978-0", "copies": 2, "note": "worn", "revision": 3});
        assert_eq!(row_from_json(&named, &by_column).unwrap_err(), "a `Book` row has no `aboutThis`");
    }

    #[test]
    fn a_record_becomes_its_row_in_column_order_and_back() {
        let record = json!({"revision": 3, "note": null, "isbn": "978-0", "copies": 2});
        let row = row_from_json(&book(), &record).unwrap();
        assert_eq!(row, vec![DbValue::Text("978-0".into()), DbValue::Integer(2), DbValue::Null, DbValue::Integer(3)]);
        assert_eq!(json_from_row(&book(), row).unwrap(), record);
    }

    #[test]
    fn a_row_that_does_not_fit_its_table_is_named() {
        assert_eq!(row_from_json(&book(), &json!({"isbn": "978-0"})).unwrap_err(), "a `Book` row has no `copies`");
        assert_eq!(
            row_from_json(&book(), &json!({"isbn": 9, "copies": 2, "note": null, "revision": 1})).unwrap_err(),
            "column `isbn` of table `Book`: a number where the column holds String"
        );
        assert_eq!(json_from_row(&book(), vec![DbValue::Null]).unwrap_err(), "a `Book` row has 4 columns and the database gave 1");
    }
}
