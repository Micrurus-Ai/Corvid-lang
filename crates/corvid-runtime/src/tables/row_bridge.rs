//! What a built program's row needs from the runtime as it crosses to
//! and from the table code: the columns public JSON has no form for.
//!
//! A built program hands the runtime a row as JSON in the one process,
//! never over a wire. Two kinds of column have no public JSON, and each
//! crosses only here. A sealed `Secret` crosses as its text, sealed or
//! opened with its database's keyring ([`Sealing`]). An `Embedding<m>`
//! crosses as the native tensor's own JSON (`TensorValue::to_json`),
//! stored with the identity of the column's declared model and read back
//! only for it ([`Embeddings`]), through the functions the interpreter's
//! columns use (`embedding_column`). Without this context each is
//! refused, as public JSON refuses it.

use serde_json::Value as J;

use super::sealed::Sealing;
use super::{ColumnKind, DeclaredTable, TableRef};
use crate::db::DbValue;

/// The context a table's rows cross with in a built program.
pub(crate) struct RowBridge {
    pub(crate) sealing: Option<Sealing>,
    pub(crate) embeddings: Option<Embeddings>,
}

impl RowBridge {
    /// What `table`'s rows need: its keyring when it has a sealed column,
    /// its models' identities when it has an embedding column.
    pub(crate) fn for_table(runtime: &crate::Runtime, table: &DeclaredTable) -> Result<Self, String> {
        Ok(Self { sealing: Sealing::for_table(runtime, table)?, embeddings: Embeddings::for_table(runtime, table)? })
    }

    /// Check each embedding column's model against the one the database
    /// recorded for it, as the interpreter does before it uses the table
    /// (`Runtime::check_embedding_models`).
    pub(crate) async fn check_models(&self, runtime: &crate::Runtime, target: &TableRef<'_>) -> Result<(), crate::RuntimeError> {
        match &self.embeddings {
            Some(embeddings) => runtime.check_embedding_models(target, &embeddings.models()).await,
            None => Ok(()),
        }
    }
}

/// One embedding column's model: its column, its declared name and its
/// identity.
struct ColumnModel {
    column: String,
    model: String,
    identity: String,
}

/// The models of a table's embedding columns, by column position.
pub(crate) struct Embeddings {
    by_column: Vec<Option<ColumnModel>>,
}

impl Embeddings {
    /// `None` when `table` has no embedding column. A column whose model
    /// the runtime has not registered is refused in the interpreter's
    /// words.
    fn for_table(runtime: &crate::Runtime, table: &DeclaredTable) -> Result<Option<Self>, String> {
        if !table.kinds.iter().any(|kind| matches!(kind, ColumnKind::Embedding { .. })) {
            return Ok(None);
        }
        let by_column = table
            .columns
            .iter()
            .zip(&table.kinds)
            .enumerate()
            .map(|(at, (column, kind))| {
                if !matches!(kind, ColumnKind::Embedding { .. }) {
                    return Ok(None);
                }
                let model = table
                    .embedding_models
                    .get(at)
                    .cloned()
                    .flatten()
                    .ok_or_else(|| format!("column `{column}` of table `{}` holds an embedding of no declared model", table.name))?;
                let identity = runtime
                    .embedding_identity(&model)
                    .ok_or_else(|| format!("the model `{model}` was not registered as an embedding model"))?;
                Ok(Some(ColumnModel { column: column.clone(), model, identity }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Some(Self { by_column }))
    }

    /// `(column, model, identity)` for each embedding column.
    fn models(&self) -> Vec<(String, String, String)> {
        self.by_column.iter().flatten().map(|m| (m.column.clone(), m.model.clone(), m.identity.clone())).collect()
    }

    fn column(&self, at: usize) -> Result<&ColumnModel, String> {
        self.by_column.get(at).and_then(Option::as_ref).ok_or_else(|| "the column holds no embedding".to_string())
    }

    /// The column value for the vector at position `at`, from its tensor
    /// JSON.
    pub(crate) fn store(&self, at: usize, kind: ColumnKind, nullable: bool, json: &J) -> Result<DbValue, String> {
        if nullable && json.is_null() {
            return Ok(DbValue::Null);
        }
        let ColumnKind::Embedding { dimension } = kind else { return Err("the column holds no embedding".into()) };
        let column = self.column(at)?;
        let vector = corvid_models::TensorValue::from_json(json).map_err(|problem| format!("a `{}` embedding: {problem}", column.model))?;
        if vector.shape != [u64::from(dimension)] {
            return Err(format!("a vector of shape {:?}, and `{}` declares `embeds: {dimension}`", vector.shape, column.model));
        }
        crate::embedding_column::column_value(&column.model, &column.identity, &vector)
    }

    /// The tensor JSON of the vector the column at position `at` stored.
    pub(crate) fn read(&self, at: usize, kind: ColumnKind, nullable: bool, stored: DbValue) -> Result<J, String> {
        if nullable && stored == DbValue::Null {
            return Ok(J::Null);
        }
        let ColumnKind::Embedding { dimension } = kind else { return Err("the column holds no embedding".into()) };
        let column = self.column(at)?;
        Ok(crate::embedding_column::vector_from_column(&column.model, &column.identity, dimension, stored)?.to_json())
    }
}
