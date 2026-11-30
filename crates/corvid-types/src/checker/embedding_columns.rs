//! Where a table may hold an `Embedding<m>` (embeddings E2b).
//!
//! An embedding is stored as its vector, with its model's identity, in a
//! column of its own: `meaning: Embedding<text_small>`, or
//! `Option<Embedding<text_small>>` for a row not embedded yet. Inside a
//! record, a list or a map it would be JSON, which an embedding has none
//! of, so it is refused there. On both engines the column holds the
//! vector with its model's identity (E2b on SQLite, E3a on PostgreSQL).

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Decl, File, TableDecl};

/// Whether a column of this type is an embedding column `nearest` can
/// search: `Embedding<m>`, or `Option<Embedding<m>>` for a row not
/// embedded yet.
fn is_embedding_column(ty: &Type) -> bool {
    match ty.untainted() {
        Type::Embedding(_) => true,
        Type::Option(inner) => matches!(inner.untainted(), Type::Embedding(_)),
        _ => false,
    }
}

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

    /// `searched approximately` (embeddings E3b-3): only on an embedding
    /// column, and only where an approximate index can be built, which is
    /// PostgreSQL with pgvector. On SQLite it is refused rather than searched
    /// exactly, because the source asked for something else.
    fn check_approximate_columns(&mut self, table: &TableDecl) {
        let engine = crate::table_ops::table_database(self.file, &table.record.name.name)
            .and_then(|database| database.engine.as_ref().map(|engine| engine.name.clone()));
        for column in &table.approximate {
            let Some(field) = table.declared_fields().iter().find(|field| field.name.name == column.name) else { continue };
            let Some(resolved) = self.type_refs.get(&field.ty.span()).cloned() else { continue };
            let embedding = is_embedding_column(&resolved);
            let reason = if !embedding {
                Some(format!("`searched approximately` is for an embedding column, and `{}` holds `{}`", column.name, self.type_name(&resolved)))
            } else if engine.as_deref() != Some("postgres") {
                Some(
                    "`searched approximately` needs an approximate index, which PostgreSQL with pgvector builds and SQLite does not; on SQLite remove it, and the column is searched exactly"
                        .to_string(),
                )
            } else {
                None
            };
            if let Some(reason) = reason {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ApproximateSearchUnavailable { table: table.record.name.name.clone(), column: column.name.clone(), reason },
                    column.span,
                ));
            }
        }
    }

    /// `table T grounded:` (embeddings E4c-1) grounds what a `nearest`
    /// search of it returns, so a table with no embedding column to
    /// search would declare a guarantee nothing gives.
    fn check_grounded_table(&mut self, table: &TableDecl) {
        if !table.grounded {
            return;
        }
        let searchable = table.declared_fields().iter().any(|field| {
            self.type_refs.get(&field.ty.span()).is_some_and(is_embedding_column)
        });
        if !searchable {
            self.errors.push(TypeError::new(
                TypeErrorKind::GroundedTableNotSearchable { table: table.record.name.name.clone() },
                table.record.name.span,
            ));
        }
    }

    fn check_table_embeddings(&mut self, table: &TableDecl) {
        self.check_approximate_columns(table);
        self.check_grounded_table(table);
        for field in table.declared_fields() {
            let Some(resolved) = self.type_refs.get(&field.ty.span()).cloned() else { continue };
            let own_column = is_embedding_column(&resolved);
            let reason = if own_column {
                None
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
