//! Which sum type a variant belongs to, wherever the type is declared.
//!
//! A variant of a type declared in this file is found through the
//! resolver's `variant_owners`. A variant of a type imported with `use`
//! comes with the type (see the proposal "An imported sum type's
//! variants"): the resolver declares it with the type's name in this
//! file and its index, and the declaration itself is read from the
//! module that owns it. Construction, patterns and exhaustiveness all
//! ask here, so the two cases cannot drift apart.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Decl, Expr, Ident, Span, SumVariant, TypeDecl, TypeRef};
use corvid_resolve::{Binding, DeclKind, DefId, ResolvedModule};

/// A variant, the sum type it belongs to, and the module that declares
/// it (`None` for this file).
pub(super) struct VariantOf<'a> {
    pub owner: Type,
    pub variant: &'a SumVariant,
    pub module: Option<&'a ResolvedModule>,
}

impl<'a> Checker<'a> {
    /// The declaration behind a record or sum type `ty`, and the module
    /// that declares it (`None` for this file).
    pub(super) fn type_decl_of(&self, ty: &Type) -> Option<(&'a TypeDecl, Option<&'a ResolvedModule>)> {
        match ty {
            Type::Struct(id) => self.types_by_id.get(id).copied().map(|decl| (decl, None)),
            Type::ImportedStruct(imported) => {
                let module = self.module_resolution?.lookup_by_path(std::path::Path::new(&imported.module_path))?;
                module.file.decls.iter().find_map(|decl| match decl {
                    Decl::Type(ty) if module.resolved.symbols.lookup_def(&ty.name.name) == Some(imported.def_id) => {
                        Some((ty, Some(module)))
                    }
                    _ => None,
                })
            }
            _ => None,
        }
    }

    /// The variant `variant_id` names: one of this file's, or one an
    /// imported sum type brings.
    pub(super) fn variant_of(&mut self, variant_id: DefId) -> Option<VariantOf<'a>> {
        if let Some((owner, index)) = self.variant_owners.get(&variant_id).copied() {
            let decl = self.types_by_id.get(&owner).copied()?;
            return Some(VariantOf { owner: Type::Struct(owner), variant: decl.variants.get(index as usize)?, module: None });
        }
        let imported = self.imported_variants.get(&variant_id)?;
        let modules = self.module_resolution?;
        let target = modules.lookup_imported_use(&imported.type_name)?;
        let module = modules.lookup_by_path(&target.module_path)?;
        let owner = self.imported_named_type(module, target.export.def_id, &target.export.name);
        let (decl, _) = self.type_decl_of(&owner)?;
        Some(VariantOf { owner, variant: decl.variants.get(imported.index as usize)?, module: Some(module) })
    }

    /// `Color.Blue` or `Color.Shade(3)`: a variant written through its
    /// type's name. That is not a form: a variant is written on its own
    /// wherever its type is in scope. Left unrefused, an imported type's
    /// name typed as unknown, a field of unknown was unknown, and the
    /// program passed the checker and failed on both tiers. Reports the
    /// error and answers the type, so nothing else is reported for it;
    /// `None` when `target.name` is anything else.
    pub(super) fn refuse_variant_through_its_type(&mut self, target: &Expr, name: &Ident, span: Span) -> Option<Type> {
        let Expr::Ident { name: type_name, .. } = target else { return None };
        let Some(Binding::Decl(id)) = self.bindings.get(&type_name.span).cloned() else { return None };
        let ty = match self.symbols.get(id).kind {
            DeclKind::Type => Type::Struct(id),
            DeclKind::ImportedUse => {
                let modules = self.module_resolution?;
                let target = modules.lookup_imported_use(&type_name.name)?;
                if !matches!(target.export.kind, DeclKind::Type) {
                    return None;
                }
                let module = modules.lookup_by_path(&target.module_path)?;
                self.imported_named_type(module, target.export.def_id, &target.export.name)
            }
            _ => return None,
        };
        let (decl, _) = self.type_decl_of(&ty)?;
        let variant = decl.variants.iter().find(|variant| variant.name.name == name.name)?;
        let write = if variant.fields.is_empty() { name.name.clone() } else { format!("{}(...)", name.name) };
        self.errors.push(TypeError::new(
            TypeErrorKind::VariantThroughItsType { type_name: type_name.name.clone(), variant: name.name.clone(), write },
            span,
        ));
        Some(ty)
    }

    /// Whether `variant_id` is a variant at all, local or imported.
    pub(super) fn is_variant(&self, variant_id: DefId) -> bool {
        self.variant_owners.contains_key(&variant_id) || self.imported_variants.contains_key(&variant_id)
    }

    /// A declared field's type, read in the module that declares it.
    pub(super) fn field_type_in(&mut self, ty: &TypeRef, module: Option<&ResolvedModule>) -> Type {
        match module {
            Some(module) => self.imported_type_ref_to_type(ty, module),
            None => self.type_ref_to_type(ty),
        }
    }
}
