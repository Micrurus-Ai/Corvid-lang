//! Which model each embedding column was made for, recorded in the
//! migration history (embedding models MI-1).
//!
//! A vector compares only with vectors from the model that made it. The
//! column type carries the length, `EMBEDDING BLOB(1536)` or `vector(1536)`,
//! but two models of one length share it, so a model swapped under one
//! declared name changes no column. Each database therefore keeps one small
//! table, written only by planned migrations, holding the identity of the
//! model each embedding column was made for (the identity a trace records
//! and each SQLite value carries). `corvid migrate plan` reads it from the
//! history and refuses a column whose declared model is another, before
//! any migration is written.

use super::schema::quote;
use super::TableSchema;

/// The table recording each embedding column's model.
pub const RECORD_TABLE: &str = "corvid_embedding_models";

/// The statement creating [`RECORD_TABLE`] if the history has none, the
/// same on both engines.
pub fn create_record_table_sql() -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {} (\n    \"table_name\" TEXT NOT NULL,\n    \"column_name\" TEXT NOT NULL,\n    \"model_identity\" TEXT NOT NULL,\n    PRIMARY KEY (\"table_name\", \"column_name\")\n);",
        quote(RECORD_TABLE)
    )
}

/// The statements that bring `table`'s records to its declarations, or why
/// they cannot.
///
/// - `recorded` is each `(column, identity)` the history records for the
///   table.
/// - `legacy_comment` gives the identity a column's PostgreSQL comment
///   records, for a history written before this record existed.
///
/// A column recorded under its old name follows a `renamed from`. A column
/// with no record is recorded with its declared model, unless an older
/// comment names another. A retired column's record is deleted.
pub fn plan_embedding_records(
    table: &TableSchema,
    recorded: &[(String, String)],
    legacy_comment: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<String>, Vec<String>> {
    let record = quote(RECORD_TABLE);
    let mut statements = Vec::new();
    let mut refusals = Vec::new();
    let recorded_as = |name: &str| recorded.iter().find(|(column, _)| column == name).map(|(_, identity)| identity.as_str());
    for (column, identity) in &table.embedding_models {
        let old = table.renamed.iter().find(|(field, _)| field == column).map(|(_, old)| old.as_str());
        let found = recorded_as(column).map(|identity| (column.as_str(), identity)).or_else(|| {
            let old = old?;
            recorded_as(old).map(|identity| (old, identity))
        });
        let made_for = match found {
            Some((_, recorded)) => Some(recorded.to_string()),
            None => legacy_comment(column).or_else(|| old.and_then(legacy_comment)),
        };
        if made_for.as_deref().is_some_and(|made_for| made_for != identity) {
            refusals.push(format!(
                "table `{}`: column `{column}` was made for another embedding model than it now declares, and no stored vector converts to another model's; add a new column, embed the text into it, then retire this one",
                table.name
            ));
            continue;
        }
        match found {
            Some((name, _)) if name != column => statements.push(format!(
                "UPDATE {record} SET \"column_name\" = {} WHERE \"table_name\" = {} AND \"column_name\" = {};",
                literal(column),
                literal(&table.name),
                literal(name)
            )),
            Some(_) => {}
            None => statements.push(format!(
                "INSERT INTO {record} (\"table_name\", \"column_name\", \"model_identity\") VALUES ({}, {}, {});",
                literal(&table.name),
                literal(column),
                literal(identity)
            )),
        }
    }
    for retired in &table.retired {
        if recorded_as(retired).is_some() {
            statements.push(format!(
                "DELETE FROM {record} WHERE \"table_name\" = {} AND \"column_name\" = {};",
                literal(&table.name),
                literal(retired)
            ));
        }
    }
    if refusals.is_empty() {
        Ok(statements)
    } else {
        Err(refusals)
    }
}

/// `text` as an SQL string literal.
pub(super) fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::TableEngine;
    use corvid_types::Type;

    fn table(embedding_models: Vec<(&str, &str)>) -> TableSchema {
        TableSchema {
            name: "Passage".into(),
            keys: vec!["id".into()],
            columns: vec![crate::tables::TableColumn::of("id", &Type::String)],
            renamed: Vec::new(),
            retired: Vec::new(),
            engine: TableEngine::Sqlite,
            database: "notes".into(),
            unique: Vec::new(),
            indexes: Vec::new(),
            embedding_models: embedding_models.into_iter().map(|(c, i)| (c.to_string(), i.to_string())).collect(),
            numbered: false,
        }
    }

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn a_new_column_is_recorded_and_a_recorded_one_left_alone() {
        let declared = table(vec![("meaning", "abc")]);
        let planned = plan_embedding_records(&declared, &[], &none).unwrap();
        assert_eq!(
            planned,
            ["INSERT INTO \"corvid_embedding_models\" (\"table_name\", \"column_name\", \"model_identity\") VALUES ('Passage', 'meaning', 'abc');"]
        );
        assert!(plan_embedding_records(&declared, &[("meaning".into(), "abc".into())], &none).unwrap().is_empty());
    }

    #[test]
    fn another_model_under_the_same_column_is_refused() {
        let declared = table(vec![("meaning", "abc")]);
        let refusals = plan_embedding_records(&declared, &[("meaning".into(), "xyz".into())], &none).unwrap_err();
        assert!(refusals[0].contains("column `meaning` was made for another embedding model"), "{refusals:?}");
        // An older Postgres history's comment counts as the record.
        let refusals = plan_embedding_records(&declared, &[], &|_| Some("xyz".into())).unwrap_err();
        assert_eq!(refusals.len(), 1);
        assert_eq!(plan_embedding_records(&declared, &[], &|_| Some("abc".into())).unwrap().len(), 1, "recorded once");
    }

    #[test]
    fn a_rename_moves_the_record_and_retirement_deletes_it() {
        let mut declared = table(vec![("vector", "abc")]);
        declared.renamed = vec![("vector".into(), "meaning".into())];
        declared.retired = vec!["old_meaning".into()];
        let recorded = [("meaning".to_string(), "abc".to_string()), ("old_meaning".to_string(), "def".to_string())];
        let planned = plan_embedding_records(&declared, &recorded, &none).unwrap();
        assert_eq!(
            planned,
            [
                "UPDATE \"corvid_embedding_models\" SET \"column_name\" = 'vector' WHERE \"table_name\" = 'Passage' AND \"column_name\" = 'meaning';",
                "DELETE FROM \"corvid_embedding_models\" WHERE \"table_name\" = 'Passage' AND \"column_name\" = 'old_meaning';",
            ]
        );
    }
}
