//! Where a table may hold an `Embedding<m>` (embeddings E2b).
//!
//! An embedding is stored as its vector, with its model's identity, in a
//! column of its own: `meaning: Embedding<text_small>`, or
//! `Option<Embedding<text_small>>` for a row not embedded yet. Inside a
//! record, a list or a map it would be JSON, which an embedding has none
//! of, so it is refused there. On PostgreSQL the column comes with
//! pgvector (E3); until then it is refused by name, never stored as
//! something weaker.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Decl, File, TableDecl};

impl<'a> Checker<'a> {
    /// Runs after `record_signature_types`, so every column type is
    /// resolved.
    pub(super) fn check_embedding_columns(&mut self, file: &File) {
        for decl in &file.decls {
            if let Decl::Table(table) = decl {
                self.check_table_embeddings(table);
            }
        }
    }

    fn check_table_embeddings(&mut self, table: &TableDecl) {
        let engine = crate::table_ops::table_database(self.file, &table.record.name.name)
            .and_then(|database| database.engine.as_ref().map(|engine| engine.name.clone()));
        for field in table.declared_fields() {
            let Some(resolved) = self.type_refs.get(&field.ty.span()).cloned() else { continue };
            let own_column = match resolved.untainted() {
                Type::Embedding(_) => true,
                Type::Option(inner) => matches!(inner.untainted(), Type::Embedding(_)),
                _ => false,
            };
            let reason = if own_column {
                match engine.as_deref() {
                    Some("postgres") => Some(
                        "on PostgreSQL an embedding column comes with pgvector (embeddings E3), which is not built yet; keep the table in a SQLite database for now"
                            .to_string(),
                    ),
                    _ => None,
                }
            } else {
                self.type_reached(&resolved, |ty| matches!(ty, Type::Embedding(_))).map(|at| {
                    format!(
                        "an embedding{at} would be stored as JSON, which it has none of; give it a column of its own, as `{}: Embedding<model>`",
                        field.name.name
                    )
                })
            };
            if let Some(reason) = reason {
                self.errors.push(TypeError::new(
                    TypeErrorKind::EmbeddingColumn { table: table.record.name.name.clone(), column: field.name.name.clone(), reason },
                    field.ty.span(),
                ));
            }
        }
    }
}
