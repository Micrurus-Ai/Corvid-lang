//! How a PostgreSQL database's catalog is read for the planner: a table's
//! stored columns and indexes, the embedding models its record table
//! holds, and the model an older migration recorded in a column's comment.
//!
//! The one copy of each query and of how its rows are read. `corvid
//! migrate` asks them on a blocking connection inside its transaction;
//! the start check asks them on the program's own pool, all at once, into
//! a [`CatalogSnapshot`] the planner's comparison then reads.
//! `postgres::Row` is `tokio_postgres::Row`, so both read the rows here.

use super::postgres::PostgresTables;
use super::{MigrationHistory, StoredColumn, StoredIndex, TableSchema, EMBEDDING_RECORD_TABLE};
use crate::errors::RuntimeError;
use std::collections::HashMap;
use tokio_postgres::Row;

/// A table's columns in the current schema, in order; no rows when there
/// is no such table. Its one parameter is the table's name.
pub const STORED_COLUMNS_SQL: &str =
    // The key is read from `pg_catalog`: `information_schema` shows a
    // constraint only to a role that may change the table, so to one that
    // may only read it every table seemed to have no key. A column the
    // key's index only carries, `PRIMARY KEY (id) INCLUDE (title)`, comes
    // after its key columns and is none.
    // A pgvector column reports `USER-DEFINED`; its type with the
    // dimension, `vector(3)`, is what the planner reads.
    "SELECT c.column_name::text,
            CASE WHEN c.udt_name = 'vector' THEN (
                SELECT format_type(a.atttypid, a.atttypmod) FROM pg_catalog.pg_attribute a
                JOIN pg_catalog.pg_class cl ON cl.oid = a.attrelid
                JOIN pg_catalog.pg_namespace ns ON ns.oid = cl.relnamespace
                WHERE ns.nspname = c.table_schema AND cl.relname = c.table_name AND a.attname = c.column_name
            ) ELSE coalesce(c.domain_name, c.data_type) END::text,
            c.is_nullable = 'NO',
            EXISTS (
                SELECT 1 FROM pg_catalog.pg_index i
                JOIN pg_catalog.pg_class t ON t.oid = i.indrelid
                JOIN pg_catalog.pg_namespace n ON n.oid = t.relnamespace
                CROSS JOIN LATERAL unnest(i.indkey::int2[]) WITH ORDINALITY AS k(attnum, position)
                JOIN pg_catalog.pg_attribute a ON a.attrelid = t.oid AND a.attnum = k.attnum
                WHERE i.indisprimary AND k.position <= i.indnkeyatts AND n.nspname = c.table_schema
                  AND t.relname = c.table_name AND a.attname = c.column_name
            ),
            c.is_identity = 'YES'
     FROM information_schema.columns c
     WHERE c.table_schema = current_schema() AND c.table_name = $1
     ORDER BY c.ordinal_position";

/// One row of [`STORED_COLUMNS_SQL`].
pub fn stored_column(row: &Row) -> StoredColumn {
    StoredColumn { name: row.get(0), sql_type: row.get(1), not_null: row.get(2), primary_key: row.get(3), numbered: row.get(4) }
}

/// A table's indexes in the current schema, each with its key columns in
/// order (none when a key is an expression), whether it is unique and
/// whether it is partial. Its one parameter is the table's name.
pub const STORED_INDEXES_SQL: &str = "SELECT ic.relname::text, i.indisunique, i.indpred IS NOT NULL,
            CASE WHEN 0 = ANY (i.indkey::int2[]) THEN ARRAY[]::text[] ELSE ARRAY(
                SELECT a.attname::text FROM unnest(i.indkey::int2[]) WITH ORDINALITY AS k(attnum, position)
                JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.attnum
                WHERE k.position <= i.indnkeyatts ORDER BY k.position
            ) END,
            am.amname::text,
            ARRAY(
                SELECT oc.opcname::text FROM unnest(i.indclass::oid[]) WITH ORDINALITY AS k(key_class, position)
                JOIN pg_catalog.pg_opclass oc ON oc.oid = k.key_class
                ORDER BY k.position
            ),
            NOT EXISTS (
                SELECT 1 FROM unnest(i.indclass::oid[], i.indcollation::oid[], i.indkey::int2[]) WITH ORDINALITY AS k(key_class, key_collation, key_attnum, position)
                JOIN pg_catalog.pg_opclass oc ON oc.oid = k.key_class
                LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.key_attnum
                WHERE k.position <= i.indnkeyatts AND (NOT oc.opcdefault OR k.key_collation <> COALESCE(a.attcollation, 0))
            )
     FROM pg_catalog.pg_index i
     JOIN pg_catalog.pg_class ic ON ic.oid = i.indexrelid
     JOIN pg_catalog.pg_am am ON am.oid = ic.relam
     JOIN pg_catalog.pg_class t ON t.oid = i.indrelid
     JOIN pg_catalog.pg_namespace n ON n.oid = t.relnamespace
     WHERE n.nspname = current_schema() AND t.relname = $1
     ORDER BY 1";

/// One row of [`STORED_INDEXES_SQL`].
pub fn stored_index(row: &Row) -> StoredIndex {
    StoredIndex {
        name: row.get(0),
        unique: row.get(1),
        partial: row.get(2),
        columns: row.get(3),
        method: row.get(4),
        operator_classes: row.get(5),
        plain_keys: row.get(6),
    }
}

/// Whether the embedding record table exists in the current schema, as
/// every other query here reads only that schema; one row, one column. A
/// record table in a later schema on `search_path` is another history's,
/// and reading it would plan against records these tables never had. Its
/// one parameter is the record table's name, [`EMBEDDING_RECORD_TABLE`].
pub const RECORD_TABLE_EXISTS_SQL: &str = "SELECT to_regclass(quote_ident(current_schema()) || '.' || quote_ident($1)) IS NOT NULL";

/// Each `(column, model identity)` the record table holds for a table,
/// asked only once [`RECORD_TABLE_EXISTS_SQL`] says it exists. Its one
/// parameter is the table's name.
pub fn recorded_models_sql() -> String {
    format!("SELECT \"column_name\", \"model_identity\" FROM \"{EMBEDDING_RECORD_TABLE}\" WHERE \"table_name\" = $1")
}

/// One row of [`recorded_models_sql`].
pub fn recorded_model(row: &Row) -> (String, String) {
    (row.get(0), row.get(1))
}

/// A column's comment; its parameters are the table's name and the
/// column's.
pub const COLUMN_COMMENT_SQL: &str = "SELECT col_description(c.oid, a.attnum)::text FROM pg_catalog.pg_class c \
     JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
     JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid \
     WHERE n.nspname = current_schema() AND c.relname = $1 AND a.attname = $2";

/// The model identity the comment in [`COLUMN_COMMENT_SQL`]'s rows
/// records, as migrations written before the record table did.
pub fn comment_identity(rows: &[Row]) -> Option<String> {
    rows.first()
        .and_then(|row| row.get::<_, Option<String>>(0))
        .and_then(|comment| crate::embedding_column::comment_identity(&comment).map(str::to_string))
}

/// The columns whose comments may record `schema`'s embedding models:
/// each embedding column under its name and under the name it is renamed
/// from.
pub fn legacy_comment_columns(schema: &TableSchema) -> Vec<&str> {
    let mut names = Vec::new();
    for (column, _) in &schema.embedding_models {
        names.push(column.as_str());
        names.extend(schema.renamed.iter().filter(|(field, _)| field == column).map(|(_, old)| old.as_str()));
    }
    names
}

/// A live PostgreSQL database's catalog for the declared tables, read once
/// on the program's own connection, for the start check.
///
/// The planner's comparison (`stored_differences`) asks a history one
/// table at a time and does not wait; the program's connection answers
/// asynchronously. So every answer the comparison can ask for is read
/// first, and the comparison then reads them here. Like
/// `LiveSqliteHistory`, it never runs SQL: the start check must not
/// change a database.
#[derive(Debug, Default)]
pub struct CatalogSnapshot {
    tables: HashMap<String, TableCatalog>,
}

#[derive(Debug, Default)]
struct TableCatalog {
    columns: Vec<StoredColumn>,
    indexes: Vec<StoredIndex>,
    recorded: Vec<(String, String)>,
    comments: HashMap<String, String>,
}

impl CatalogSnapshot {
    /// Read what the comparison asks of each of `schemas`.
    pub async fn read(connection: &PostgresTables, schemas: &[TableSchema]) -> Result<Self, RuntimeError> {
        let has_records: bool = connection
            .catalog_rows(RECORD_TABLE_EXISTS_SQL, &[&EMBEDDING_RECORD_TABLE])
            .await?
            .first()
            .is_some_and(|row| row.get(0));
        let mut snapshot = Self::default();
        for schema in schemas {
            let table = schema.name.as_str();
            let mut read = TableCatalog {
                columns: connection.catalog_rows(STORED_COLUMNS_SQL, &[&table]).await?.iter().map(stored_column).collect(),
                indexes: connection.catalog_rows(STORED_INDEXES_SQL, &[&table]).await?.iter().map(stored_index).collect(),
                ..TableCatalog::default()
            };
            if has_records {
                read.recorded = connection.catalog_rows(&recorded_models_sql(), &[&table]).await?.iter().map(recorded_model).collect();
            }
            for column in legacy_comment_columns(schema) {
                if let Some(identity) = comment_identity(&connection.catalog_rows(COLUMN_COMMENT_SQL, &[&table, &column]).await?) {
                    read.comments.insert(column.to_string(), identity);
                }
            }
            snapshot.tables.insert(schema.name.clone(), read);
        }
        Ok(snapshot)
    }

    fn table(&self, table: &str) -> anyhow::Result<&TableCatalog> {
        self.tables
            .get(table)
            .ok_or_else(|| anyhow::anyhow!("internal error: the start check asked about table `{table}`, whose catalog it did not read"))
    }
}

impl MigrationHistory for CatalogSnapshot {
    fn run(&mut self, _sql: &str) -> anyhow::Result<()> {
        anyhow::bail!("internal error: the start check asked to change a live database")
    }

    fn stored_columns(&mut self, table: &str) -> anyhow::Result<Vec<StoredColumn>> {
        Ok(self.table(table)?.columns.clone())
    }

    fn recorded_models(&mut self, table: &str) -> anyhow::Result<Vec<(String, String)>> {
        Ok(self.table(table)?.recorded.clone())
    }

    fn legacy_comments(&mut self, schema: &TableSchema) -> anyhow::Result<HashMap<String, String>> {
        Ok(self.table(&schema.name)?.comments.clone())
    }

    fn stored_indexes(&mut self, table: &str) -> anyhow::Result<Vec<StoredIndex>> {
        Ok(self.table(table)?.indexes.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{EMBEDDING_RECORD_TABLE, RECORD_TABLE_EXISTS_SQL};

    /// A record table in a later schema on `search_path` is another
    /// history's: only the current schema's is this history's.
    #[test]
    fn a_record_table_counts_only_in_the_current_schema() {
        let Ok(url) = std::env::var("CORVID_TEST_POSTGRES_URL") else {
            eprintln!("skipping: set CORVID_TEST_POSTGRES_URL to read the catalog on PostgreSQL");
            return;
        };
        let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("connect");
        // One transaction, rolled back at the end, so the schemas go with it.
        client.batch_execute("BEGIN").expect("begin");
        let (current, later) = (format!("corvid_catalog_current_{}", std::process::id()), format!("corvid_catalog_later_{}", std::process::id()));
        client.batch_execute(&format!(
            "CREATE SCHEMA {current}; CREATE SCHEMA {later};
             CREATE TABLE {later}.\"{EMBEDDING_RECORD_TABLE}\" (table_name text);
             SET LOCAL search_path = {current}, {later};"
        ))
        .unwrap();
        let exists = |client: &mut postgres::Client| -> bool { client.query_one(RECORD_TABLE_EXISTS_SQL, &[&EMBEDDING_RECORD_TABLE]).unwrap().get(0) };
        assert!(!exists(&mut client), "the later schema's record table is not this history's");
        client.batch_execute(&format!("CREATE TABLE {current}.\"{EMBEDDING_RECORD_TABLE}\" (table_name text)")).unwrap();
        assert!(exists(&mut client), "the current schema's record table is");
        client.batch_execute("ROLLBACK").expect("rollback");
    }
}
