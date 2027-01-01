//! The declaration a type names, whichever file declares it: the checker's
//! one lookup, as `corvid_ir::declared_type` is the lowered program's.
//!
//! The checker keeps two spellings of a declared type, one for this file
//! and one for an imported one. A rule that looked among this file's
//! declarations alone refused or misread the same type from another file
//! (readiness items 667, 715 and 1215 to 1221).

use super::json_methods::imported_type_decl;
use super::Checker;
use crate::types::Type;
use corvid_ast::TypeDecl;
use corvid_resolve::ResolvedModule;
use std::path::Path;

impl<'a> Checker<'a> {
    /// The declaration of a record or sum type, and its module when it
    /// was imported.
    pub(super) fn declared_type(&self, ty: &Type) -> Option<(&'a TypeDecl, Option<&'a ResolvedModule>)> {
        match ty {
            Type::Struct(id) => self.types_by_id.get(id).copied().map(|decl| (decl, None)),
            Type::ImportedStruct(imported) => {
                let module = self.module_resolution?.lookup_by_path(Path::new(&imported.module_path))?;
                imported_type_decl(module, imported.def_id).map(|decl| (decl, Some(module)))
            }
            _ => None,
        }
    }

    /// [`Self::declared_type`], for a record alone.
    pub(super) fn declared_record(&self, ty: &Type) -> Option<(&'a TypeDecl, Option<&'a ResolvedModule>)> {
        self.declared_type(ty).filter(|(decl, _)| decl.variants.is_empty() && decl.alias.is_none())
    }
}
