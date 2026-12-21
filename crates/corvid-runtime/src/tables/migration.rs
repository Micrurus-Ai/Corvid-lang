//! Planning a change to a stored table (B09 P3).
//!
//! The planner compares a declared table with the columns its stored
//! version has and writes the SQL that turns one into the other. It
//! never guesses about data:
//!
//! - A column is renamed only when the declaration says
//!   `renamed from`, because a rename looks the same as a drop and an
//!   add.
//! - A stored column is dropped only when the declaration says
//!   `retired`, because dropping loses its data. Any other stored
//!   column the declaration lacks is refused by name.
//! - A new column must be an `Option`, because Corvid has no value to
//!   give existing rows. The refusal says how to add a required column:
//!   add it as an `Option`, fill it, then make it required.
//! - A column's type may change only where every stored value converts
//!   exactly: to or from an `Option` of the same type, and from `Int`
//!   to `Float`. Making a column required fails while a row still has
//!   no value, and the migration then leaves the table as it was.
//!
//! Renames, new columns and retired columns use `ALTER TABLE`. On
//! Postgres a type or nullability change is `ALTER COLUMN` too. SQLite
//! cannot alter a column, so there the change rebuilds the table:
//! create it under a temporary name, copy every row, drop the old table
//! and rename the new one. `corvid migrate up` runs each migration in one transaction, so a
//! failed copy changes nothing.

use super::{create_table_named, quote, ColumnKind, TableSchema};
use crate::tables::TableColumn;
use std::collections::BTreeSet;

/// One column of a stored table, as the engine's catalog reports it
/// (`pragma_table_info` on SQLite, `information_schema` on Postgres).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredColumn {
    pub name: String,
    pub sql_type: String,
    pub not_null: bool,
    pub primary_key: bool,
}

/// Why the planner will not write a table's change: what differs between
/// the stored table and its declaration, and how to plan it. Shown whole
/// it is one sentence, "difference; fix", as `corvid migrate plan` prints
/// it. The start check names only the difference, because for a database
/// changed by hand the planner's fix is not the fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRefusal {
    pub difference: String,
    pub fix: String,
    /// The difference as what is stored against what is declared, for a
    /// database that is meant to be as declared already; the same as
    /// `difference` where that already says it so.
    pub stored: String,
}

impl PlanRefusal {
    fn new(difference: String, fix: &str) -> Self {
        Self { stored: difference.clone(), difference, fix: fix.to_string() }
    }

    /// A refusal whose difference is worded as stored against declared.
    pub fn stated(difference: String) -> Self {
        Self::new(difference, "")
    }

    fn stored_as(mut self, stored: String) -> Self {
        self.stored = stored;
        self
    }
}

impl std::fmt::Display for PlanRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.fix.is_empty() {
            f.write_str(&self.difference)
        } else {
            write!(f, "{}; {}", self.difference, self.fix)
        }
    }
}

/// The statements that bring a stored table to its declaration, and a
/// line per change for the person reviewing them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableChange {
    pub statements: Vec<String>,
    /// Each change, as the migration makes it ("rename `title` to `name`").
    pub summary: Vec<String>,
    /// The same changes, as what is stored against what is declared
    /// ("column `name` is still stored as `title`"), for a database that
    /// is meant to be as declared already.
    pub differences: Vec<String>,
}

/// Where a declared column's values come from.
enum Source<'a> {
    /// A stored column, under this name.
    Stored(&'a StoredColumn),
    /// No stored column: the column is new.
    New,
}

/// Plan the change from `stored` to `table`. `Ok(None)` when the stored
/// table already matches; `Err` lists every change the planner refuses.
pub fn plan_table_change(table: &TableSchema, stored: &[StoredColumn]) -> Result<Option<TableChange>, Vec<PlanRefusal>> {
    let by_name = |name: &str| stored.iter().find(|c| c.name == name);
    let mut refusals = Vec::new();
    let mut claimed = BTreeSet::new();
    let mut columns = Vec::new();
    for column in &table.columns {
        let name = &column.name;
        let renamed_from = table.renamed.iter().find(|(field, _)| field == name).map(|(_, old)| old.as_str());
        let source = match (by_name(name), renamed_from.and_then(by_name)) {
            (Some(column), _) => Source::Stored(column),
            (None, Some(column)) => Source::Stored(column),
            (None, None) => Source::New,
        };
        if let Source::Stored(column) = &source {
            claimed.insert(column.name.clone());
        }
        columns.push((name.as_str(), column, source));
    }

    let mut retired = Vec::new();
    for column in stored {
        if claimed.contains(&column.name) {
            continue;
        }
        if table.retired.contains(&column.name) {
            retired.push(column.name.as_str());
        } else {
            refusals.push(PlanRefusal::new(
                format!("table `{}` stores column `{}`, which it no longer declares", table.name, column.name),
                &format!("declare it again, name it in `renamed from` on the field it became, or write `retired {}` to drop it and its data", column.name),
            )
            .stored_as(format!("table `{}` stores column `{}`, which the program does not declare", table.name, column.name)));
        }
    }

    let mut renames = Vec::new();
    let mut added = Vec::new();
    let mut altered: Vec<Alteration<'_>> = Vec::new();
    for (name, column, source) in &columns {
        let (kind, nullable) = (column.kind, column.nullable);
        let is_key = table.keys.iter().any(|key| key == name);
        match source {
            Source::New => {
                if is_key {
                    refusals.push(
                        PlanRefusal::new(format!("table `{}` gains the key `{name}`", table.name), "changing a table's key is not planned, so create a new table")
                            .stored_as(format!("table `{}`: key `{name}` is declared but not stored", table.name)),
                    );
                } else if !nullable {
                    refusals.push(
                        PlanRefusal::new(
                            format!("table `{}` gains the required column `{name}`, and existing rows have no value for it", table.name),
                            "declare it as an `Option` first, fill it, then make it required",
                        )
                        .stored_as(format!("table `{}`: column `{name}` is declared but not stored", table.name)),
                    );
                } else {
                    added.push((*name, kind));
                }
            }
            Source::Stored(column) => {
                if column.name != *name {
                    renames.push((column.name.as_str(), *name));
                }
                if column.primary_key != is_key {
                    refusals.push(PlanRefusal::new(
                        format!(
                            "table `{}`: `{name}` {} the stored key",
                            table.name,
                            if is_key { "is declared the key but is not" } else { "is no longer the key but is" }
                        ),
                        "changing a table's key is not planned, so create a new table",
                    )
                    .stored_as(format!(
                        "table `{}`: `{name}` {}",
                        table.name,
                        if is_key { "is declared the key but is not stored as the key" } else { "is stored as the key but is not declared the key" }
                    )));
                    continue;
                }
                let Some(stored_kind) = table.engine.kind_of(&column.sql_type) else {
                    refusals.push(PlanRefusal::new(
                        format!(
                            "table `{}`: column `{}` has the type `{}`, which Corvid does not create, so the planner cannot tell how its values are stored",
                            table.name, column.name, column.sql_type
                        ),
                        "",
                    ));
                    continue;
                };
                let kind_changes = stored_kind != kind;
                let null_changes = column.not_null == nullable;
                if kind_changes && matches!((stored_kind, kind), (ColumnKind::Embedding { .. }, _) | (_, ColumnKind::Embedding { .. })) {
                    // Vectors of another length come from another model, so
                    // no stored value converts; the text must be embedded
                    // again.
                    refusals.push(PlanRefusal::new(
                        format!(
                            "table `{}`: column `{name}` changes from {} to {}, and no stored vector converts to another model's",
                            table.name,
                            kind_label(stored_kind),
                            kind_label(kind)
                        ),
                        "add a new column, embed the text into it, then retire this one",
                    )
                    .stored_as(stored_label(&table.name, name, stored_kind, column.not_null, kind, nullable)));
                } else if kind_changes && !(stored_kind == ColumnKind::Integer && kind == ColumnKind::Real) {
                    refusals.push(PlanRefusal::new(
                        format!(
                            "table `{}`: column `{name}` changes from {} to {}, which does not convert every stored value exactly",
                            table.name,
                            kind_label(stored_kind),
                            kind_label(kind)
                        ),
                        "add a new column, fill it from this one, then retire this one",
                    )
                    .stored_as(stored_label(&table.name, name, stored_kind, column.not_null, kind, nullable)));
                } else if kind_changes || null_changes {
                    altered.push(Alteration {
                        name,
                        label: change_label(name, stored_kind, column.not_null, kind, nullable),
                        stored: column_stored_label(name, stored_kind, column.not_null, kind, nullable),
                        new_type: kind_changes.then_some(kind),
                        nullable: null_changes.then_some(nullable),
                    });
                }
            }
        }
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    if renames.is_empty() && added.is_empty() && retired.is_empty() && altered.is_empty() {
        return Ok(None);
    }

    let mut summary = Vec::new();
    summary.extend(renames.iter().map(|(old, new)| format!("rename `{old}` to `{new}`")));
    summary.extend(added.iter().map(|(name, _)| format!("add `{name}`")));
    summary.extend(retired.iter().map(|name| format!("drop retired `{name}` and its data")));
    summary.extend(altered.iter().map(|a| a.label.clone()));
    let mut differences = Vec::new();
    differences.extend(renames.iter().map(|(old, new)| format!("column `{new}` is still stored as `{old}`")));
    differences.extend(added.iter().map(|(name, _)| format!("column `{name}` is declared but not stored")));
    differences.extend(retired.iter().map(|name| format!("column `{name}` is retired but still stored")));
    differences.extend(altered.iter().map(|a| a.stored.clone()));

    let table_name = quote(&table.name);
    let statements = if altered.is_empty() || !table.engine.rebuilds_to_alter() {
        let mut statements = Vec::new();
        for (old, new) in &renames {
            statements.push(format!("ALTER TABLE {table_name} RENAME COLUMN {} TO {};", quote(old), quote(new)));
        }
        for (name, kind) in &added {
            if let Some(definition) = table.engine.domain_definition(*kind) {
                if !statements.contains(&definition) {
                    statements.push(definition);
                }
            }
            // An embedding column's model is recorded in the history's
            // record table (`plan_embedding_records`), never its comment.
            statements.push(format!("ALTER TABLE {table_name} ADD COLUMN {} {};", quote(name), table.engine.column_type(*kind)));
        }
        for name in &retired {
            statements.push(format!("ALTER TABLE {table_name} DROP COLUMN {};", quote(name)));
        }
        // Postgres alters a column in place; renames ran first, so the
        // column has its declared name.
        for alteration in &altered {
            let column = quote(alteration.name);
            if let Some(kind) = alteration.new_type {
                statements.push(format!("ALTER TABLE {table_name} ALTER COLUMN {column} TYPE {};", table.engine.column_type(kind)));
            }
            match alteration.nullable {
                Some(true) => statements.push(format!("ALTER TABLE {table_name} ALTER COLUMN {column} DROP NOT NULL;")),
                Some(false) => statements.push(format!("ALTER TABLE {table_name} ALTER COLUMN {column} SET NOT NULL;")),
                None => {}
            }
        }
        statements
    } else {
        rebuild_statements(table, &columns)
    };
    Ok(Some(TableChange { statements, summary, differences }))
}

/// A stored column whose type or nullability changes.
struct Alteration<'a> {
    name: &'a str,
    label: String,
    /// The same change, as stored against declared.
    stored: String,
    /// The new storage kind, when it changes.
    new_type: Option<ColumnKind>,
    /// Whether the column now admits no value, when that changes.
    nullable: Option<bool>,
}

/// Create the declared table under a temporary name, copy every row
/// into it converting where the type changed, then replace the old one.
fn rebuild_statements(table: &TableSchema, columns: &[(&str, &TableColumn, Source<'_>)]) -> Vec<String> {
    let temporary = format!("{}__corvid_rebuild", table.name);
    let mut targets = Vec::new();
    let mut values = Vec::new();
    for (name, declared, source) in columns {
        let Source::Stored(column) = source else { continue };
        targets.push(quote(name));
        let converts_to_real = declared.kind == ColumnKind::Real
            && table.engine.kind_of(&column.sql_type) == Some(ColumnKind::Integer);
        values.push(if converts_to_real {
            format!("CAST({} AS REAL)", quote(&column.name))
        } else {
            quote(&column.name)
        });
    }
    vec![
        create_table_named(table, &temporary).trim_end().to_string(),
        format!(
            "INSERT INTO {} ({}) SELECT {} FROM {};",
            quote(&temporary),
            targets.join(", "),
            values.join(", "),
            quote(&table.name)
        ),
        format!("DROP TABLE {};", quote(&table.name)),
        format!("ALTER TABLE {} RENAME TO {};", quote(&temporary), quote(&table.name)),
    ]
}

fn kind_label(kind: ColumnKind) -> String {
    match kind {
        ColumnKind::Json => kind.type_name().to_string(),
        ColumnKind::Embedding { dimension } => format!("an embedding of {dimension} numbers"),
        kind => format!("`{}`", kind.type_name()),
    }
}

/// A column's kind, with "an optional" before it when it may hold no value.
fn describe(kind: ColumnKind, optional: bool) -> String {
    if optional { format!("an optional {}", kind_label(kind)) } else { kind_label(kind) }
}

/// A stored column whose type or nullability is not as declared, as what
/// is stored against what is declared.
fn stored_label(table: &str, name: &str, from: ColumnKind, from_not_null: bool, to: ColumnKind, to_nullable: bool) -> String {
    format!("table `{table}`: {}", column_stored_label(name, from, from_not_null, to, to_nullable))
}

/// [`stored_label`] without the table, for a line the table already heads.
fn column_stored_label(name: &str, from: ColumnKind, from_not_null: bool, to: ColumnKind, to_nullable: bool) -> String {
    format!("column `{name}` is stored as {}; the program declares {}", describe(from, !from_not_null), describe(to, to_nullable))
}

fn change_label(name: &str, from: ColumnKind, from_not_null: bool, to: ColumnKind, to_nullable: bool) -> String {
    let mut label = format!("change `{name}` from {} to {}", describe(from, !from_not_null), describe(to, to_nullable));
    if from_not_null == to_nullable && !to_nullable {
        label.push_str("; the migration fails, changing nothing, while any row has no value");
    }
    label
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_types::Type;

    fn column(name: &str, sql_type: &str, not_null: bool, primary_key: bool) -> StoredColumn {
        StoredColumn { name: name.into(), sql_type: sql_type.into(), not_null, primary_key }
    }

    fn stored() -> Vec<StoredColumn> {
        vec![
            column("id", "INTEGER", true, true),
            column("name", "TEXT", true, false),
            column("count", "INTEGER", true, false),
            column("legacy", "TEXT", false, false),
            column("revision", "INTEGER", true, false),
        ]
    }

    fn table(columns: Vec<(&str, Type)>, renamed: &[(&str, &str)], retired: &[&str]) -> TableSchema {
        TableSchema {
            name: "Shelf".into(),
            keys: vec!["id".into()],
            columns: columns.into_iter().map(|(n, t)| crate::tables::TableColumn::of(n, &t)).collect(),
            renamed: renamed.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            retired: retired.iter().map(|s| s.to_string()).collect(),
            engine: crate::tables::TableEngine::Sqlite,
            database: "library".into(),
            unique: Vec::new(),
            indexes: Vec::new(),
            embedding_models: Vec::new(),
            numbered: false,
        }
    }

    fn optional(ty: Type) -> Type {
        Type::Option(Box::new(ty))
    }

    #[test]
    fn renames_additions_and_retirements_alter_the_table() {
        let declared = table(
            vec![
                ("id", Type::Int),
                ("title", Type::String),
                ("count", Type::Int),
                ("note", optional(Type::String)),
                ("revision", Type::Int),
            ],
            &[("title", "name")],
            &["legacy"],
        );
        let change = plan_table_change(&declared, &stored()).unwrap().expect("a change");
        assert_eq!(
            change.statements,
            vec![
                "ALTER TABLE \"Shelf\" RENAME COLUMN \"name\" TO \"title\";",
                "ALTER TABLE \"Shelf\" ADD COLUMN \"note\" TEXT;",
                "ALTER TABLE \"Shelf\" DROP COLUMN \"legacy\";",
            ]
        );
    }

    #[test]
    fn each_change_is_also_worded_as_stored_against_declared() {
        let declared = table(
            vec![
                ("id", Type::Int),
                ("title", Type::String),
                ("count", optional(Type::Int)),
                ("note", optional(Type::String)),
                ("revision", Type::Int),
            ],
            &[("title", "name")],
            &["legacy"],
        );
        let change = plan_table_change(&declared, &stored()).unwrap().expect("a change");
        assert_eq!(
            change.differences,
            vec![
                "column `title` is still stored as `name`",
                "column `note` is declared but not stored",
                "column `legacy` is retired but still stored",
                "column `count` is stored as `Int`; the program declares an optional `Int`",
            ]
        );
        assert_eq!(change.differences.len(), change.summary.len(), "one wording of each change: {:#?}", change.summary);
    }

    #[test]
    fn a_refused_change_is_also_worded_as_stored_against_declared() {
        let narrowed = table(vec![("id", Type::Int), ("name", Type::Int), ("count", Type::Int), ("revision", Type::Int)], &[], &["legacy"]);
        let refusals = plan_table_change(&narrowed, &stored()).unwrap_err();
        let stored: Vec<&str> = refusals.iter().map(|refusal| refusal.stored.as_str()).collect();
        assert_eq!(stored, vec!["table `Shelf`: column `name` is stored as `String`; the program declares `Int`"]);
        assert!(refusals[0].difference.contains("changes from `String` to `Int`"), "the planner keeps its own words: {refusals:#?}");
    }

    #[test]
    fn an_undeclared_drop_and_a_required_addition_are_refused() {
        let declared = table(
            vec![("id", Type::Int), ("name", Type::String), ("count", Type::Int), ("shelf", Type::String), ("revision", Type::Int)],
            &[],
            &[],
        );
        let refusals = plan_table_change(&declared, &stored()).unwrap_err();
        assert!(refusals.iter().map(|r| r.to_string()).any(|r| r.contains("stores column `legacy`") && r.contains("retired legacy")), "{refusals:#?}");
        assert!(refusals.iter().map(|r| r.to_string()).any(|r| r.contains("required column `shelf`")), "{refusals:#?}");
    }

    #[test]
    fn an_exact_type_change_rebuilds_and_a_lossy_one_is_refused() {
        let widened = table(
            vec![("id", Type::Int), ("name", optional(Type::String)), ("count", Type::Float), ("revision", Type::Int)],
            &[],
            &["legacy"],
        );
        let change = plan_table_change(&widened, &stored()).unwrap().expect("a change");
        assert!(change.statements[0].starts_with("CREATE TABLE \"Shelf__corvid_rebuild\""), "{:#?}", change.statements);
        assert_eq!(
            change.statements[1],
            "INSERT INTO \"Shelf__corvid_rebuild\" (\"id\", \"name\", \"count\", \"revision\") SELECT \"id\", \"name\", CAST(\"count\" AS REAL), \"revision\" FROM \"Shelf\";"
        );

        let lossy = table(
            vec![("id", Type::Int), ("name", Type::Int), ("count", Type::Int), ("revision", Type::Int)],
            &[],
            &["legacy"],
        );
        let refusals = plan_table_change(&lossy, &stored()).unwrap_err();
        assert!(refusals.iter().map(|r| r.to_string()).any(|r| r.contains("`name` changes from `String` to `Int`")), "{refusals:#?}");
    }

    /// Adding an embedding column on Postgres (embeddings E3b) begins with
    /// the pgvector extension and adds the column alone: its model is
    /// recorded in the history's record table by `plan_embedding_records`,
    /// never in a column comment (embedding models MI-2).
    #[test]
    fn adding_an_embedding_column_on_postgres_writes_no_comment() {
        let embedding = Type::Option(Box::new(Type::Embedding(corvid_types::EmbeddingOf { model: "m".into(), dimension: 3, identity: "m".into() })));
        let mut wider = table(vec![("id", Type::Int), ("meaning", embedding), ("revision", Type::Int)], &[], &[]);
        wider.engine = super::super::TableEngine::Postgres { tls: false, connections: 1 };
        wider.embedding_models = vec![("meaning".into(), "abc".into())];
        let stored = vec![column("id", "bigint", true, true), column("revision", "bigint", true, false)];
        let change = plan_table_change(&wider, &stored).unwrap().expect("a change");
        assert_eq!(
            change.statements,
            vec![
                "CREATE EXTENSION IF NOT EXISTS vector;".to_string(),
                "ALTER TABLE \"Shelf\" ADD COLUMN \"meaning\" vector(3);".to_string(),
            ]
        );
    }

    /// A vector of another length is another model's, so changing an
    /// embedding's dimension is refused with the way to re-embed.
    #[test]
    fn changing_an_embeddings_dimension_is_refused() {
        let embedding = |dimension| Type::Embedding(corvid_types::EmbeddingOf { model: "m".into(), dimension, identity: "m".into() });
        let stored = vec![column("id", "INTEGER", true, true), column("meaning", "EMBEDDING BLOB(3)", true, false), column("revision", "INTEGER", true, false)];
        let same = table(vec![("id", Type::Int), ("meaning", embedding(3)), ("revision", Type::Int)], &[], &[]);
        assert!(plan_table_change(&same, &stored).unwrap().is_none(), "the same dimension needs no change");
        let wider = table(vec![("id", Type::Int), ("meaning", embedding(4)), ("revision", Type::Int)], &[], &[]);
        let refusals = plan_table_change(&wider, &stored).unwrap_err();
        assert!(
            refusals.iter().map(|r| r.to_string()).any(|r| r.contains("from an embedding of 3 numbers to an embedding of 4 numbers") && r.contains("embed the text into it")),
            "{refusals:#?}"
        );
    }

    #[test]
    fn changing_which_columns_form_the_key_is_refused() {
        let mut widened = table(
            vec![("id", Type::Int), ("name", Type::String), ("count", Type::Int), ("revision", Type::Int)],
            &[],
            &["legacy"],
        );
        widened.keys = vec!["id".into(), "name".into()];
        let refusals = plan_table_change(&widened, &stored()).unwrap_err();
        assert!(refusals.iter().map(|r| r.to_string()).any(|r| r.contains("`name` is declared the key but is not")), "{refusals:#?}");
    }

    #[test]
    fn a_matching_table_needs_no_change() {
        let same = table(
            vec![("id", Type::Int), ("name", Type::String), ("count", Type::Int), ("revision", Type::Int)],
            &[("name", "old_name")],
            &["legacy", "long_gone"],
        );
        let mut columns = stored();
        columns.retain(|c| c.name != "legacy");
        assert_eq!(plan_table_change(&same, &columns).unwrap(), None);
    }

    #[test]
    fn a_planned_rebuild_runs_on_sqlite() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE \"Shelf\" (\"id\" INTEGER PRIMARY KEY NOT NULL, \"name\" TEXT NOT NULL, \"count\" INTEGER NOT NULL, \"legacy\" TEXT, \"revision\" INTEGER NOT NULL);
                 INSERT INTO \"Shelf\" VALUES (1, 'Reading', 3, 'x', 2);",
            )
            .unwrap();
        let declared = table(
            vec![("id", Type::Int), ("title", optional(Type::String)), ("count", Type::Float), ("revision", Type::Int)],
            &[("title", "name")],
            &["legacy"],
        );
        let change = plan_table_change(&declared, &stored()).unwrap().expect("a change");
        connection.execute_batch(&change.statements.join("\n")).expect("the plan runs");
        let (title, count): (String, f64) = connection
            .query_row("SELECT \"title\", \"count\" FROM \"Shelf\" WHERE \"id\" = 1", [], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        assert_eq!((title.as_str(), count), ("Reading", 3.0));
    }
}
