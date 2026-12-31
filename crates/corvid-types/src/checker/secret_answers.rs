//! A program's own tool, or a function it imports from Python, declared to
//! answer with a `Secret`.
//!
//! Such an answer arrives as JSON, and no JSON makes a `Secret`. Where every
//! answer of the declared type holds one, no call can work: an error. Where
//! some answer does not (`None` of an `Option<Secret>`), that answer works
//! today, so it is a warning until the period `docs/stability.md` gives is
//! over.

use super::json_methods::imported_type_decl;
use super::Checker;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::secret_answers::runtime_answers_with;
use crate::types::Type;
use corvid_ast::{Decl, ExtendMethodKind, Field, File, Ident, TypeRef};
use corvid_resolve::{DefId, ResolvedModule};
use std::path::Path;

impl Checker<'_> {
    /// Runs after `record_signature_types`, so every type is resolved.
    pub(super) fn check_secret_answers(&mut self, file: &File) {
        for decl in &file.decls {
            match decl {
                Decl::Tool(tool) => self.check_tool_answer(&tool.name, &tool.return_ty),
                Decl::Extend(extend) => {
                    for method in &extend.methods {
                        if let ExtendMethodKind::Tool(tool) = &method.kind {
                            self.check_tool_answer(&tool.name, &tool.return_ty);
                        }
                    }
                }
                Decl::Import(import) => {
                    for function in &import.python_functions {
                        self.check_secret_answer(&function.name, &function.return_ty);
                    }
                }
                _ => {}
            }
        }
    }

    /// The runtime answers a tool by its name, a method's too. A Python
    /// function is called in Python, whatever it is named, so this
    /// exemption is not for one.
    fn check_tool_answer(&mut self, name: &Ident, return_ty: &TypeRef) {
        let by_the_runtime = self.type_refs.get(&return_ty.span()).is_some_and(|ty| runtime_answers_with(&name.name, ty));
        if !by_the_runtime {
            self.check_secret_answer(name, return_ty);
        }
    }

    fn check_secret_answer(&mut self, name: &Ident, return_ty: &TypeRef) {
        let Some(resolved) = self.type_refs.get(&return_ty.span()).cloned() else { return };
        let Some(at) = self.secret_reached(&resolved) else { return };
        let function = name.name.clone();
        if self.every_value_holds_a_secret(&resolved, &mut Vec::new()) {
            self.errors.push(TypeError::new(TypeErrorKind::SecretAnswered { function, at }, return_ty.span()));
        } else {
            self.warnings.push(TypeWarning::new(TypeWarningKind::SecretMayBeAnswered { function, at }, return_ty.span()));
        }
    }

    /// Whether no value of `ty` is without a `Secret`. A wrapper that is not
    /// named here has a value that holds nothing (`None`, an empty list), or
    /// is not known to have none: then the declaration is warned about, and
    /// a program that works is not refused.
    fn every_value_holds_a_secret(&mut self, ty: &Type, seen: &mut Vec<(String, DefId)>) -> bool {
        match ty {
            Type::Secret => true,
            Type::Grounded(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => self.every_value_holds_a_secret(inner, seen),
            Type::Result(ok, err) => self.every_value_holds_a_secret(ok, seen) && self.every_value_holds_a_secret(err, seen),
            Type::Struct(id) => self.every_declared_value_holds_a_secret((String::new(), *id), seen),
            Type::ImportedStruct(imported) => {
                self.every_declared_value_holds_a_secret((imported.module_path.clone(), imported.def_id), seen)
            }
            _ => false,
        }
    }

    /// A record holds one when a field of it always does, a choice when
    /// every case of it does. `declared` is the module's path, empty for
    /// this file, and the type in it.
    fn every_declared_value_holds_a_secret(&mut self, declared: (String, DefId), seen: &mut Vec<(String, DefId)>) -> bool {
        if seen.contains(&declared) {
            return false;
        }
        let (decl, module) = if declared.0.is_empty() {
            (self.types_by_id.get(&declared.1).copied(), None)
        } else {
            let module = self.module_resolution.and_then(|modules| modules.lookup_by_path(Path::new(&declared.0)));
            (module.and_then(|module| imported_type_decl(module, declared.1)), module)
        };
        let Some(decl) = decl else { return false };
        seen.push(declared);
        let holds = if decl.variants.is_empty() {
            self.a_field_always_holds_a_secret(&decl.fields, module, seen)
        } else {
            decl.variants.iter().all(|variant| self.a_field_always_holds_a_secret(&variant.fields, module, seen))
        };
        seen.pop();
        holds
    }

    fn a_field_always_holds_a_secret(
        &mut self,
        fields: &[Field],
        module: Option<&ResolvedModule>,
        seen: &mut Vec<(String, DefId)>,
    ) -> bool {
        fields.iter().any(|field| {
            let ty = self.declared_field_type(field, module);
            self.every_value_holds_a_secret(&ty, seen)
        })
    }
}
