//! Which sum type a variant belongs to, wherever the type is declared.
//!
//! A variant of a type declared in this file is found through the
//! resolver's `variant_owners`. A variant of a type imported with `use`
//! comes with the type (see the proposal "An imported sum type's
//! variants"): the resolver declares it with the type's name in this
//! file and its index, and the declaration itself is read from the
//! module that owns it. Construction, patterns and exhaustiveness all
//! ask here, so the two cases cannot drift apart.

use super::{Checker, ImportedCallKind, ImportedCallTarget};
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

/// The sum type `module` declares with a variant called `name`, public or
/// not, and the variant's index.
pub(super) fn sum_type_with_variant<'m>(module: &'m ResolvedModule, name: &str) -> Option<(&'m TypeDecl, usize)> {
    module.file.decls.iter().find_map(|decl| match decl {
        Decl::Type(ty) => ty.variants.iter().position(|variant| variant.name.name == name).map(|index| (ty, index)),
        _ => None,
    })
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

    /// The sum type in the module imported as `alias` that declares a
    /// variant called `name`, public or not, and the variant's index.
    pub(super) fn type_declaring_variant(&self, alias: &str, name: &str) -> Option<(&'a ResolvedModule, &'a TypeDecl, usize)> {
        let module = self.module_resolution?.modules.get(alias)?;
        sum_type_with_variant(module, name).map(|(ty, index)| (module, ty, index))
    }

    /// `lib.Red`: the variant `name` of a public sum type the module
    /// imported as `alias` declares, and what lowering needs to build
    /// or match it. A module imported whole brings its types' variants
    /// under its alias, as `use` brings them bare.
    pub(super) fn variant_in_module(&mut self, alias: &str, name: &str) -> Option<(VariantOf<'a>, ImportedCallTarget)> {
        let (module, decl, index) = self.type_declaring_variant(alias, name)?;
        let export = module.exports.get(&decl.name.name).filter(|export| export.kind == DeclKind::Type)?;
        let owner = self.imported_named_type(module, export.def_id, &export.name);
        let target = ImportedCallTarget {
            module_path: module.path.to_string_lossy().into_owned(),
            def_id: export.def_id,
            name: name.to_string(),
            kind: ImportedCallKind::Variant { index: index as u32 },
        };
        Some((VariantOf { owner, variant: &decl.variants[index], module: Some(module) }, target))
    }

    /// The name to report as private for `alias.name`: a variant is
    /// never public or private itself, its type is.
    pub(super) fn private_member_name(&self, alias: &str, name: &str) -> String {
        self.type_declaring_variant(alias, name).map_or_else(|| name.to_string(), |(_, decl, _)| decl.name.name.clone())
    }

    /// The variant a module-qualified pattern names (`lib.Red`,
    /// `lib.Shade(n)`), recorded for lowering under the variant name's
    /// span. Reports why when there is none.
    pub(super) fn module_variant_pattern(&mut self, alias: &Ident, name: &Ident) -> Option<VariantOf<'a>> {
        let kind = match self.module_resolution {
            // Checked alone, as a qualified type is: an alias the file
            // never imports names nothing, read or not.
            None if !self.file_imports_alias(&alias.name) => TypeErrorKind::UnknownImportAlias { alias: alias.name.clone() },
            None => TypeErrorKind::ImportsNotLoaded { alias: alias.name.clone(), name: name.name.clone() },
            Some(modules) if !modules.modules.contains_key(&alias.name) => TypeErrorKind::UnknownImportAlias { alias: alias.name.clone() },
            Some(_) => match self.variant_in_module(&alias.name, &name.name) {
                Some((found, target)) => {
                    self.imported_calls.insert(name.span, target);
                    return Some(found);
                }
                None => match self.type_declaring_variant(&alias.name, &name.name) {
                    Some((_, decl, _)) => TypeErrorKind::ImportedDeclIsPrivate { alias: alias.name.clone(), name: decl.name.name.clone() },
                    None => TypeErrorKind::ModuleHasNoVariant { alias: alias.name.clone(), name: name.name.clone() },
                },
            },
        };
        self.errors.push(TypeError::new(kind, alias.span.merge(name.span)));
        None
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
