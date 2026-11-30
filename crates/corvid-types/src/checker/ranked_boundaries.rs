//! Where a `Ranked<T>` may appear (embeddings E2).
//!
//! A `Ranked` is one result of a search or a reranker: its item and the
//! score the search measured. A program passes results around, returns
//! them from routes and actions, and hands them to a prompt to answer from.
//! What it cannot do is make a score up: a prompt's result would be a
//! model claiming one, and a table column or a store field would read one
//! back that nothing measured. Those three places are refused.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Decl, ExtendMethodKind, Field, File, TypeRef};

impl<'a> Checker<'a> {
    /// Runs after `record_signature_types`, so every type is resolved.
    pub(super) fn check_ranked_boundaries(&mut self, file: &File) {
        for decl in &file.decls {
            match decl {
                Decl::Prompt(prompt) => self.refuse_ranked_at(&prompt.return_ty, "a prompt's result"),
                Decl::Extend(ext) => {
                    for method in &ext.methods {
                        if let ExtendMethodKind::Prompt(prompt) = &method.kind {
                            self.refuse_ranked_at(&prompt.return_ty, "a prompt's result");
                        }
                    }
                }
                Decl::Table(table) => self.refuse_ranked_in_fields(&table.record.fields, "a table column"),
                Decl::Store(store) => self.refuse_ranked_in_fields(&store.fields, "a store field"),
                _ => {}
            }
        }
    }

    fn refuse_ranked_in_fields(&mut self, fields: &[Field], place: &str) {
        for field in fields {
            self.refuse_ranked_at(&field.ty, place);
        }
    }

    fn refuse_ranked_at(&mut self, ty: &TypeRef, place: &str) {
        let Some(resolved) = self.type_refs.get(&ty.span()) else { return };
        if resolved.mentions(&|ty| matches!(ty, Type::Ranked(_))) {
            self.errors.push(TypeError::new(TypeErrorKind::RankedOutsideSearch { place: place.to_string() }, ty.span()));
        }
    }
}
