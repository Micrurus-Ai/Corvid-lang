//! How declared tables are stored (B09): the column kind each field
//! type maps to, the SQL type each kind declares, and the
//! `CREATE TABLE` statement for a declared table.

use super::TableEngine;
use corvid_types::Type;

pub use corvid_types::table_columns::{column_kind, is_sealed_column, untainted, ColumnKind};

/// One declared column as it is stored: its name, the kind of value it
/// holds and whether it may be empty. This is all the planner and the
/// `CREATE TABLE` statement read of a field's type, so a declared table is
/// plain data a built program can carry.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TableColumn {
    pub name: String,
    pub kind: ColumnKind,
    pub nullable: bool,
}

impl TableColumn {
    /// The column a field named `name` of type `ty` is stored as
    /// ([`column_kind`]).
    pub fn of(name: impl Into<String>, ty: &Type) -> Self {
        let (kind, nullable) = column_kind(ty);
        Self { name: name.into(), kind, nullable }
    }
}

/// A table's declared shape: its name, key and typed columns, with
/// `revision` last, and the history clauses the migration planner reads.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TableSchema {
    pub name: String,
    /// The key's columns, in declaration order.
    pub keys: Vec<String>,
    pub columns: Vec<TableColumn>,
    /// `(field, old name)` for each `renamed from`.
    pub renamed: Vec<(String, String)>,
    /// Stored columns declared `retired`.
    pub retired: Vec<String>,
    /// The engine its database runs on.
    pub engine: TableEngine,
    /// The name of the database it lives in, which groups a program's
    /// tables into one migration history per database.
    pub database: String,
    /// Each `unique` rule's columns (B09 P10).
    pub unique: Vec<Vec<String>>,
    /// The indexes its queries and `unique` rules need (B09 P9, P10).
    pub indexes: Vec<super::TableIndex>,
    /// Each embedding column and the identity of the model it holds vectors
    /// from (embeddings E3b), recorded in the column's comment on Postgres.
    pub embedding_models: Vec<(String, String)>,
    /// `key id: Int numbered`: the table gives each new row its number.
    pub numbered: bool,
}

/// The `CREATE TABLE` statement for a declared table, on SQLite.
pub fn create_table_sql(table: &TableSchema) -> String {
    create_table_sql_on(table, TableEngine::Sqlite)
}

/// The `CREATE TABLE` statement for a declared table on `engine`.
pub fn create_table_sql_on(table: &TableSchema, engine: TableEngine) -> String {
    create_table_named_on(table, &table.name, engine)
}

/// [`create_table_sql`] under another name, for rebuilding a table.
pub(super) fn create_table_named(table: &TableSchema, name: &str) -> String {
    create_table_named_on(table, name, TableEngine::Sqlite)
}

fn create_table_named_on(table: &TableSchema, name: &str, engine: TableEngine) -> String {
    let columns = table
        .columns
        .iter()
        .map(|TableColumn { name, kind, nullable }| {
            let (kind, nullable) = (*kind, *nullable);
            // A one-column key is declared on its column; a key of several
            // columns is a table constraint after the columns.
            let is_key = table.keys.len() == 1 && table.keys[0] == *name;
            // A numbered key: `AUTOINCREMENT` is what keeps SQLite from
            // giving a deleted row's number again. It follows `PRIMARY
            // KEY` directly.
            if is_key && table.numbered && !engine.is_postgres() {
                return format!("    {} INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL", quote(name));
            }
            let key = if is_key { " PRIMARY KEY" } else { "" };
            let null = if nullable { "" } else { " NOT NULL" };
            format!("    {} {}{key}{null}", quote(name), engine.column_type(kind))
        })
        .collect::<Vec<_>>()
        .join(",\n");
    let constraint = if table.keys.len() > 1 {
        let keys = table.keys.iter().map(|key| quote(key)).collect::<Vec<_>>().join(", ");
        format!(",\n    PRIMARY KEY ({keys})")
    } else {
        String::new()
    };
    // Postgres declares money and time columns with domains, created
    // first and only once each.
    let mut domains = Vec::new();
    for column in &table.columns {
        if let Some(definition) = engine.domain_definition(column.kind) {
            if !domains.contains(&definition) {
                domains.push(definition);
            }
        }
    }
    let domains: String = domains.into_iter().map(|d| d + "\n").collect();
    // An embedding column's model is recorded in the history's record table
    // (`plan_embedding_records`, embedding models MI-2), never its comment.
    format!("{domains}CREATE TABLE {} (\n{columns}{constraint}\n);\n", quote(name))
}

/// `name` as a quoted SQL identifier.
pub(super) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
