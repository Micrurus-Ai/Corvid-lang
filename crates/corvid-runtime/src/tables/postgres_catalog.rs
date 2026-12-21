//! How a PostgreSQL database's catalog is read for the planner: a table's
//! stored columns and indexes, the embedding models its record table
//! holds, and the model an older migration recorded in a column's comment.
//!
//! The one copy of each query and of how its rows are read. `corvid
//! migrate` asks them on a blocking connection inside its transaction;
//! the start check asks them on the program's own pool. `postgres::Row` is
//! `tokio_postgres::Row`, so both read the rows here.

use super::{StoredColumn, TableSchema, EMBEDDING_RECORD_TABLE};
use tokio_postgres::Row;

/// A table's columns in the current schema, in order; no rows when there
/// is no such table. Its one parameter is the table's name.
pub const STORED_COLUMNS_SQL: &str =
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
                SELECT 1 FROM information_schema.table_constraints tc
                JOIN information_schema.key_column_usage k
                  ON k.constraint_name = tc.constraint_name AND k.table_schema = tc.table_schema
                WHERE tc.constraint_type = 'PRIMARY KEY' AND tc.table_schema = c.table_schema
                  AND tc.table_name = c.table_name AND k.column_name = c.column_name
            )
     FROM information_schema.columns c
     WHERE c.table_schema = current_schema() AND c.table_name = $1
     ORDER BY c.ordinal_position";

/// One row of [`STORED_COLUMNS_SQL`].
pub fn stored_column(row: &Row) -> StoredColumn {
    StoredColumn { name: row.get(0), sql_type: row.get(1), not_null: row.get(2), primary_key: row.get(3) }
}

/// The names of a table's indexes in the current schema. Its one
/// parameter is the table's name.
pub const STORED_INDEXES_SQL: &str =
    "SELECT indexname::text FROM pg_indexes WHERE schemaname = current_schema() AND tablename = $1 ORDER BY indexname";

/// One row of [`STORED_INDEXES_SQL`].
pub fn stored_index(row: &Row) -> String {
    row.get(0)
}

/// Whether the embedding record table exists; one row, one column. Its
/// one parameter is the record table's name, [`EMBEDDING_RECORD_TABLE`].
pub const RECORD_TABLE_EXISTS_SQL: &str = "SELECT to_regclass(quote_ident($1)) IS NOT NULL";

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
