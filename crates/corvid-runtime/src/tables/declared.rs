//! A declared table as plain data: what the source says about it, with
//! nothing of the program that declared it.
//!
//! Every table operation addresses its table through a [`TableRef`]. The
//! interpreter used to build one from the program's own types each time.
//! A built program does not carry those types, so the description lives
//! here, owned and written as JSON: the interpreter makes one from a
//! declaration, the compiler writes the same one into a built program,
//! and both address a table through [`DeclaredTable::target`].
//!
//! It names a database's key secrets and the environment variable of its
//! location. It never holds either value.

use corvid_ast::DatabaseLocation;
use corvid_ir::{IrTable, IrType};
use serde::{Deserialize, Serialize};

use super::{column_kind, ColumnKind, TableEngine, TableRef, TableTransaction};

/// One declared table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclaredTable {
    pub name: String,
    /// The key's columns, in declaration order.
    pub keys: Vec<String>,
    /// Column names in declaration order, with `revision` last.
    pub columns: Vec<String>,
    /// How each column is stored, in [`Self::columns`] order.
    pub kinds: Vec<ColumnKind>,
    /// Whether each column's field is an `Option`, in [`Self::columns`]
    /// order: an absent value is then a null column.
    pub nullable: Vec<bool>,
    /// Each `unique` rule's columns.
    pub unique: Vec<Vec<String>>,
    /// `table Chunk grounded:`: a row read from it is grounded by itself.
    pub grounded: bool,
    /// The declared model of each embedding column, in [`Self::columns`]
    /// order, `None` for every other column: a built program's vector is
    /// stored with that model's identity and read back only for it.
    #[serde(default)]
    pub embedding_models: Vec<Option<String>>,
    /// The name each column's field has in the record's public JSON, for
    /// the fields `@json(key: ...)` gives another one
    /// ([`Self::json_name`]).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub json_names: std::collections::BTreeMap<String, String>,
    pub database: DeclaredDatabase,
}

/// The `database` block a table lives in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclaredDatabase {
    pub name: String,
    /// The engine as the source names it.
    pub engine: String,
    pub location: DatabaseLocation,
    /// The `tls:` setting, for a networked engine.
    pub tls: Option<String>,
    /// The `connections:` setting, for a networked engine.
    pub connections: Option<u32>,
    /// The name of the secret holding the data key, never the key.
    pub encryption_key_secret: Option<String>,
    /// The name of the secret holding the key being rotated away from.
    pub encryption_previous_secret: Option<String>,
}

impl DeclaredTable {
    /// The table `table` declares, whose rows are `record`s.
    pub fn from_ir(table: &IrTable, record: &IrType) -> Self {
        Self {
            name: table.name.clone(),
            keys: table.keys.clone(),
            columns: table.columns.clone(),
            kinds: column_kinds(record),
            nullable: record.fields.iter().map(|field| column_kind(&field.ty).1).collect(),
            unique: table.unique.clone(),
            grounded: table.grounded,
            embedding_models: record.fields.iter().map(|field| embedding_model(&field.ty)).collect(),
            json_names: record.fields.iter().filter(|field| field.key() != field.name).map(|field| (field.name.clone(), field.key().to_string())).collect(),
            database: DeclaredDatabase {
                name: table.database.name.clone(),
                engine: table.database.engine.clone(),
                location: table.database.location.clone(),
                tls: table.database.tls.clone(),
                connections: table.database.connections,
                encryption_key_secret: table.database.encryption_key_secret.clone(),
                encryption_previous_secret: table.database.encryption_previous_secret.clone(),
            },
        }
    }

    /// The name `column`'s field has in the record's public JSON.
    pub fn json_name<'n>(&'n self, column: &'n str) -> &'n str {
        self.json_names.get(column).map_or(column, String::as_str)
    }

    /// The table as an operation sees it, on the engine its database
    /// names, inside `transaction` if there is one.
    pub fn target<'t>(&'t self, transaction: Option<&'t TableTransaction>) -> Result<TableRef<'t>, String> {
        let database = &self.database;
        let engine = TableEngine::from_declaration(&database.engine, database.tls.as_deref(), database.connections)
            .ok_or_else(|| format!("database `{}` names engine `{}`, which the runtime does not run", database.name, database.engine))?;
        Ok(TableRef {
            name: &self.name,
            database: &database.name,
            keys: &self.keys,
            columns: &self.columns,
            kinds: &self.kinds,
            unique: &self.unique,
            location: &database.location,
            engine,
            transaction,
            row_key: None,
        })
    }
}

impl DeclaredTable {
    /// Record a write in a reversible run's change log. `before` is the
    /// row's public JSON as it was (`None` for an insert); `stored` is
    /// the row the write left, or for a delete the row deleted. The one
    /// place a write is recorded, whichever tier made it.
    ///
    /// A table with a sealed column is never recorded: its rows' public
    /// form hides the secret, so restoring from it would write the
    /// redaction over the real value. A change to one leaves the log
    /// unrestorable.
    pub fn record_write(
        &self,
        log: &crate::change_log::ChangeLog,
        kind: crate::change_log::ChangeKind,
        before: Option<serde_json::Value>,
        stored: &serde_json::Value,
    ) -> Result<(), String> {
        self.record_write_with(log, kind, || Ok((before, stored.clone())))
    }

    /// [`Self::record_write`], with the rows' public JSON made only when
    /// the write is recorded: `rows` gives `(before, stored)`. A tier whose
    /// rows cannot all be written as public JSON (the interpreter's
    /// embeddings) asks for them only after the table is known to be one
    /// undo can restore, so an unrestorable write marks the log on every
    /// tier instead of failing on one.
    pub fn record_write_with(
        &self,
        log: &crate::change_log::ChangeLog,
        kind: crate::change_log::ChangeKind,
        rows: impl FnOnce() -> Result<(Option<serde_json::Value>, serde_json::Value), String>,
    ) -> Result<(), String> {
        if let Some(reason) = self.why_undo_cannot_restore() {
            log.mark_unrestorable(reason);
            return Ok(());
        }
        let (before, stored) = rows()?;
        let stored = &stored;
        let after = stored
            .get(corvid_ast::TableDecl::REVISION_FIELD)
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| format!("a `{}` row has no revision", self.name))?;
        let key = serde_json::from_str(&self.live_key(stored)?).map_err(|e| e.to_string())?;
        log.record(crate::change_log::RowChange {
            database: self.database.name.clone(),
            table: self.name.clone(),
            key,
            kind,
            before,
            after,
        });
        Ok(())
    }

    /// Why undo cannot put back a write to this table, in words the
    /// person whose change it was reads on the activity entry; `None` when
    /// it can. A `Secret` column's public form hides the secret, so a
    /// restore would write the redaction over the real value. An embedding
    /// has no form in the log yet, so its row could not be written back.
    pub fn why_undo_cannot_restore(&self) -> Option<String> {
        if self.kinds.iter().any(|kind| matches!(kind, ColumnKind::Sealed)) {
            return Some(format!("Undo cannot put back a `{}` row, because it holds a secret.", self.name));
        }
        if self.kinds.iter().any(|kind| matches!(kind, ColumnKind::Embedding { .. })) {
            return Some(format!("Undo cannot put back a `{}` row yet, because it holds an embedding.", self.name));
        }
        None
    }

    /// The key a live subscription, a commit and a change log name a row
    /// of this table by, from the row's public JSON
    /// ([`super::live::live_key_text`]).
    pub fn live_key(&self, row: &serde_json::Value) -> Result<String, String> {
        super::live::live_key_of(row, &self.keys).ok_or_else(|| format!("a `{}` row lacks one of its key fields {:?}", self.name, self.keys))
    }
}

/// How each of a record's fields is stored as a column, in declaration
/// order.
pub fn column_kinds(record: &IrType) -> Vec<ColumnKind> {
    record.fields.iter().map(|field| column_kind(&field.ty).0).collect()
}

/// The declared model of a field stored as an embedding column: an
/// `Embedding<m>` or an `Option<Embedding<m>>`, as [`column_kind`] decides.
pub fn embedding_model(ty: &corvid_types::Type) -> Option<String> {
    use corvid_types::Type;
    match ty {
        Type::Tainted(inner) | Type::Uncertain(inner) | Type::Option(inner) => match column_kind(ty).0 {
            ColumnKind::Embedding { .. } => embedding_model(inner),
            _ => None,
        },
        Type::Embedding(of) => Some(of.model.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DeclaredDatabase, DeclaredTable};
    use crate::tables::{ColumnKind, TableEngine};
    use corvid_ast::DatabaseLocation;

    fn book(engine: &str, connections: Option<u32>) -> DeclaredTable {
        DeclaredTable {
            name: "Book".into(),
            keys: vec!["isbn".into()],
            columns: vec!["isbn".into(), "copies".into(), "cover".into(), "revision".into()],
            kinds: vec![ColumnKind::Text, ColumnKind::Integer, ColumnKind::Embedding { dimension: 3 }, ColumnKind::Integer],
            nullable: vec![false, false, true, false],
            unique: vec![vec!["copies".into()]],
            grounded: true,
            embedding_models: Vec::new(),
            json_names: Default::default(),
            database: DeclaredDatabase {
                name: "shelf".into(),
                engine: engine.into(),
                location: DatabaseLocation::Env("SHELF_DATABASE".into()),
                tls: Some("disabled".into()),
                connections,
                encryption_key_secret: Some("SHELF_KEY".into()),
                encryption_previous_secret: None,
            },
        }
    }

    /// A built program reads back exactly what the compiler wrote.
    #[test]
    fn a_declared_table_reads_back_from_json_as_it_was_written() {
        let table = book("postgres", Some(4));
        let written = serde_json::to_string(&table).unwrap();
        assert_eq!(serde_json::from_str::<DeclaredTable>(&written).unwrap(), table);
        // The names of the secret and the variable, and nothing they hold.
        assert!(written.contains("SHELF_KEY") && written.contains("SHELF_DATABASE"), "{written}");
    }

    #[test]
    fn the_target_is_the_declaration_on_its_engine() {
        let table = book("postgres", Some(4));
        let target = table.target(None).unwrap();
        assert_eq!((target.name, target.database), ("Book", "shelf"));
        assert_eq!(target.keys, ["isbn".to_string()]);
        assert_eq!(target.kinds, table.kinds);
        assert_eq!(target.engine, TableEngine::Postgres { tls: false, connections: 4 });
        assert!(target.transaction.is_none() && target.row_key.is_none());
        assert_eq!(book("sqlite", None).target(None).unwrap().engine, TableEngine::Sqlite);
    }

    #[test]
    fn an_engine_the_runtime_does_not_run_is_named() {
        assert_eq!(
            book("oracle", None).target(None).unwrap_err(),
            "database `shelf` names engine `oracle`, which the runtime does not run"
        );
    }
}
