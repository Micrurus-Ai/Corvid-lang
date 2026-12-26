//! TypeRef -> Type resolution.
//!
//! Given an AST type reference (what the user wrote), produce the
//! structural `Type` the rest of the checker works with. Handles
//! primitives, user-declared structs, imported structs, and the
//! compiler-known generics (`List`, `Stream`, `Option`, `Result`,
//! `Grounded`, `Partial`, `ResumeToken`, `Weak`), plus arity validation on each generic.

use super::{is_weakable_type, Checker};
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::{ImportedStructType, Type};
use corvid_ast::{TypeRef, WeakEffectRow};

impl<'a> Checker<'a> {
    /// Resolve a type reference written in the file being checked, and
    /// record the result for IR lowering ([`super::Checked::type_refs`]).
    pub(super) fn type_ref_to_type(&mut self, tr: &TypeRef) -> Type {
        let ty = self.resolve_root_type_ref(tr);
        self.type_refs.insert(tr.span(), ty.clone());
        ty
    }

    fn resolve_root_type_ref(&mut self, tr: &TypeRef) -> Type {
        match tr {
            TypeRef::Named { name, .. } => self.named_type_to_type(&name.name, name.span),
            TypeRef::Qualified { alias, name, span } => {
                self.qualified_type_ref_to_type(&alias.name, &name.name, *span)
            }
            TypeRef::Generic { name, args, span } => {
                self.generic_type_ref_to_type(&name.name, args, *span, TypeContext::Root)
            }
            TypeRef::Weak {
                inner,
                effects,
                span,
            } => {
                let inner_ty = self.type_ref_to_type(inner);
                if !is_weakable_type(&inner_ty) && !matches!(inner_ty, Type::Unknown) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::InvalidWeakTargetType {
                            got: self.type_name(&inner_ty),
                        },
                        *span,
                    ));
                    return Type::Weak(
                        Box::new(Type::Unknown),
                        effects.unwrap_or_else(WeakEffectRow::any),
                    );
                }
                Type::Weak(
                    Box::new(inner_ty),
                    effects.unwrap_or_else(WeakEffectRow::any),
                )
            }
            // `(Int, Int) -> Int` (slice 45j) — resolves to a real
            // function type; lambdas are the values that inhabit it.
            TypeRef::Function { params, ret, .. } => Type::Function {
                params: params.iter().map(|p| self.type_ref_to_type(p)).collect(),
                ret: Box::new(self.type_ref_to_type(ret)),
                effect: corvid_ast::Effect::Safe,
                has_effects: false,
            },
            TypeRef::Tensor { element, shape, .. } => self.tensor_type(element, shape),
        }
    }

    /// `Tensor<Element, [dims]>` (B51): the element must be one a model
    /// file declares, and each dimension is a size or a name.
    pub(super) fn tensor_type(&mut self, element: &corvid_ast::Ident, shape: &[corvid_ast::TensorDim]) -> Type {
        let Some(element_type) = corvid_models::ElementType::named(&element.name) else {
            self.errors.push(TypeError::new(TypeErrorKind::TensorElementUnknown { got: element.name.clone() }, element.span));
            return Type::Unknown;
        };
        let shape = shape
            .iter()
            .map(|dim| match dim {
                corvid_ast::TensorDim::Fixed { size, .. } => corvid_models::Dim::Fixed(*size),
                corvid_ast::TensorDim::Named(name) => corvid_models::Dim::Named(name.name.clone()),
            })
            .collect();
        Type::Tensor { element: element_type, shape }
    }

    pub(super) fn imported_type_ref_to_type(
        &mut self,
        tr: &TypeRef,
        module: &corvid_resolve::ResolvedModule,
    ) -> Type {
        match tr {
            TypeRef::Named { name, .. } => self.named_type_in_module(&name.name, module),
            TypeRef::Qualified { alias, name, span } => {
                let Some(modules) = self.module_resolution else {
                    return Type::Unknown;
                };
                let Some(target_module) =
                    imported_module_alias_target(module, modules, &alias.name)
                else {
                    return Type::Unknown;
                };
                match target_module.exports.get(&name.name) {
                    Some(export) if matches!(export.kind, corvid_resolve::DeclKind::Type) => {
                        self.imported_named_type(target_module, export.def_id, &export.name)
                    }
                    Some(_) => {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::TypeAsValue {
                                name: format!("{}.{}", alias.name, name.name),
                            },
                            *span,
                        ));
                        Type::Unknown
                    }
                    None => Type::Unknown,
                }
            }
            TypeRef::Generic { name, args, span } => self.generic_type_ref_to_type(
                &name.name,
                args,
                *span,
                TypeContext::Imported(module),
            ),
            TypeRef::Weak { inner, effects, .. } => Type::Weak(
                Box::new(self.imported_type_ref_to_type(inner, module)),
                effects.unwrap_or_else(WeakEffectRow::any),
            ),
            TypeRef::Function { params, ret, .. } => Type::Function {
                params: params
                    .iter()
                    .map(|p| self.imported_type_ref_to_type(p, module))
                    .collect(),
                ret: Box::new(self.imported_type_ref_to_type(ret, module)),
                effect: corvid_ast::Effect::Safe,
                has_effects: false,
            },
            TypeRef::Tensor { element, shape, .. } => self.tensor_type(element, shape),
        }
    }

    pub(super) fn named_type_to_type(&mut self, name: &str, span: corvid_ast::Span) -> Type {
        // `DbHandle` (Phase 33S3a) and `JsonValue` / `JsonBuilder`
        // (Phase 33R5b-a) are opaque primitives produced ONLY by the
        // executing stdlib tools, so user code holding one cannot have
        // fabricated it.
        let declared = self.symbols.lookup_def(name).filter(|id| {
            matches!(
                self.symbols.get(*id).kind,
                corvid_resolve::DeclKind::Type | corvid_resolve::DeclKind::ImportedUse
            )
        });
        if let Some(known) = Type::builtin_named(name, declared.is_some()) {
            return known;
        }
        match self.symbols.lookup_def(name) {
            Some(id) => {
                let entry = self.symbols.get(id);
                if entry.kind == corvid_resolve::DeclKind::ImportedUse {
                    let imported = self.imported_use_type_to_type(name, span);
                    // A `use` of something that is not a type leaves the
                    // built-in in place.
                    if imported == Type::Unknown {
                        if let Some(known) = Type::compiler_known(name) {
                            return known;
                        }
                    }
                    return imported;
                }
                self.expand_possible_alias(id, span)
            }
            None => Type::Unknown,
        }
    }

    /// Expand a transparent type alias (slice 45n): a def whose
    /// declaration is `type X = T` resolves to T everywhere. Chains
    /// expand recursively; a cycle errors instead of recursing
    /// forever.
    pub(super) fn expand_possible_alias(&mut self, id: corvid_resolve::DefId, span: corvid_ast::Span) -> Type {
        let target = match self.types_by_id.get(&id) {
            Some(decl) => match &decl.alias {
                Some(tr) => (tr.clone(), decl.name.name.clone()),
                None => return Type::Struct(id),
            },
            None => return Type::Struct(id),
        };
        if self.alias_depth >= 32 {
            self.errors.push(TypeError::new(
                TypeErrorKind::AliasCycle { name: target.1 },
                span,
            ));
            return Type::Unknown;
        }
        self.alias_depth += 1;
        let ty = self.type_ref_to_type(&target.0);
        self.alias_depth -= 1;
        ty
    }

    fn imported_use_type_to_type(&mut self, name: &str, span: corvid_ast::Span) -> Type {
        let Some(modules) = self.module_resolution else {
            return Type::Unknown;
        };
        let Some(target) = modules.lookup_imported_use(name) else {
            self.errors.push(TypeError::new(
                TypeErrorKind::UnknownImportMember {
                    alias: "<import use>".to_string(),
                    name: name.to_string(),
                },
                span,
            ));
            return Type::Unknown;
        };
        let Some(module) = modules.lookup_by_path(&target.module_path) else {
            return Type::Unknown;
        };
        if !matches!(target.export.kind, corvid_resolve::DeclKind::Type) {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeAsValue {
                    name: name.to_string(),
                },
                span,
            ));
            return Type::Unknown;
        }
        self.imported_named_type(module, target.export.def_id, &target.export.name)
    }

    /// The type `Embedding<model>` names: the declared model's embeddings,
    /// `embeds: N` long.
    pub(super) fn embedding_type(&mut self, model: &corvid_ast::Ident) -> Type {
        let refuse = |checker: &mut Self, reason: String| {
            checker.errors.push(TypeError::new(TypeErrorKind::EmbeddingModelInvalid { got: model.name.clone(), reason }, model.span));
            Type::Unknown
        };
        // An imported sentence-transformers folder says its own length
        // (embeddings E5).
        if let Some(crate::model_table::ModelDeclaration::Embedder { dimension, sha256 }) = self.models.and_then(|models| models.declaration(&model.name)) {
            return Type::Embedding(local_embedding(&model.name, dimension, &sha256));
        }
        let declared = match self.bindings.get(&model.span) {
            Some(corvid_resolve::Binding::Decl(id)) => self.models_by_id.get(id).copied(),
            _ => None,
        };
        let Some(declared) = declared else {
            return refuse(self, format!("`{}` is not a declared `model` or an imported embedding model", model.name));
        };
        match declared_embedding(declared) {
            Some(embedding) => Type::Embedding(embedding),
            None => refuse(self, format!("the model `{}` does not say `embeds: N`, the length of its vectors", model.name)),
        }
    }

    /// `Embedding<m>` written in an imported module's signature: `m` is
    /// that module's model, so the type is that model's wherever the
    /// signature is read, and a vector from it never passes as another
    /// model's in the file that imports it.
    fn imported_embedding_type(&self, model: &corvid_ast::Ident, module: &corvid_resolve::ResolvedModule) -> Type {
        let declared = module.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Model(declared) if declared.name.name == model.name => Some(declared),
            _ => None,
        });
        if let Some(embedding) = declared.and_then(declared_embedding) {
            return Type::Embedding(embedding);
        }
        // A model folder the module imports: the driver opens every module's
        // folders before checking, so its type is the folder's, the same
        // identity the module itself sees.
        if let Some(crate::model_table::ModelDeclaration::Embedder { dimension, sha256 }) = self.models.and_then(|models| models.imported_by(&module.path, &model.name)).map(crate::model_table::ModelDeclaration::from) {
            return Type::Embedding(local_embedding(&model.name, dimension, &sha256));
        }
        // A folder that did not open (its error is reported with the
        // module) gets an identity of its own, so its vectors are kept from
        // every other model's rather than let through.
        Type::Embedding(crate::EmbeddingOf {
            model: model.name.clone(),
            dimension: 0,
            identity: format!("unresolved:{}:{}", module.path.display(), model.name),
        })
    }

    /// `detector.Outputs`, the record a call of a model with several
    /// outputs returns (Native model inference N6), from the same function
    /// that types the call. A model names no other type.
    fn model_type_ref(&mut self, model: &str, loaded: crate::model_table::ModelDeclaration, name: &str, span: corvid_ast::Span) -> Type {
        let refuse = |checker: &mut Self, reason: String| {
            checker.errors.push(TypeError::new(TypeErrorKind::ModelNotCallable { model: model.to_string(), reason }, span));
            Type::Unknown
        };
        let crate::model_table::ModelDeclaration::Tensors { signature, sha256 } = loaded else {
            return refuse(self, format!("only a model called with tensors has `{model}.{}`", crate::ModelOutputs::NAME));
        };
        if name != crate::ModelOutputs::NAME {
            return refuse(self, format!("a model names one type, `{model}.{}`, not `{model}.{name}`", crate::ModelOutputs::NAME));
        }
        match super::model_call::model_result_type(model, &signature, &sha256, self.model_output_names(model)) {
            Ok(outputs @ Type::ModelOutputs(_)) => outputs,
            Ok(tensor) => refuse(
                self,
                format!("it has one output, so a call returns `{}`; `{model}.{name}` is the record of a model with several", self.type_name(&tensor)),
            ),
            Err(reason) => refuse(self, reason),
        }
    }

    fn qualified_type_ref_to_type(
        &mut self,
        alias: &str,
        name: &str,
        span: corvid_ast::Span,
    ) -> Type {
        if let Some(loaded) = self.models.and_then(|models| models.declaration(alias)) {
            return self.model_type_ref(alias, loaded, name, span);
        }
        let Some(modules) = self.module_resolution else {
            // Checked alone, an alias the file imports may name a real
            // type in a module that was not read. An alias the file never
            // imports names nothing, read or not, and is told so.
            let kind = if self.file_imports_alias(alias) {
                TypeErrorKind::ImportsNotLoaded {
                    alias: alias.to_string(),
                    name: name.to_string(),
                }
            } else {
                TypeErrorKind::UnknownImportAlias {
                    alias: alias.to_string(),
                }
            };
            self.errors.push(TypeError::new(kind, span));
            return Type::Unknown;
        };

        match modules.lookup_member(alias, name) {
            corvid_resolve::ModuleLookup::Found { module, export } => {
                if !matches!(export.kind, corvid_resolve::DeclKind::Type) {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::TypeAsValue {
                            name: format!("{alias}.{name}"),
                        },
                        span,
                    ));
                    return Type::Unknown;
                }
                self.imported_named_type(module, export.def_id, &export.name)
            }
            corvid_resolve::ModuleLookup::UnknownAlias => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownImportAlias {
                        alias: alias.to_string(),
                    },
                    span,
                ));
                Type::Unknown
            }
            corvid_resolve::ModuleLookup::Private => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ImportedDeclIsPrivate {
                        alias: alias.to_string(),
                        name: name.to_string(),
                    },
                    span,
                ));
                Type::Unknown
            }
            corvid_resolve::ModuleLookup::UnknownMember => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownImportMember {
                        alias: alias.to_string(),
                        name: name.to_string(),
                    },
                    span,
                ));
                Type::Unknown
            }
        }
    }

    /// Whether this file has an `import ... as alias`.
    pub(super) fn file_imports_alias(&self, alias: &str) -> bool {
        self.symbols
            .lookup_def(alias)
            .is_some_and(|id| self.symbols.get(id).kind == corvid_resolve::DeclKind::Import)
    }

    /// The type a public type declared in another module stands for.
    /// A record or sum type is an imported struct; an alias
    /// (`public type Customers = List<Customer>`) expands to its target,
    /// resolved in the declaring module, exactly as a local alias does.
    pub(super) fn imported_named_type(
        &mut self,
        module: &corvid_resolve::ResolvedModule,
        def_id: corvid_resolve::DefId,
        name: &str,
    ) -> Type {
        let alias_target = module.file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Type(t) if module.resolved.symbols.lookup_def(&t.name.name) == Some(def_id) => {
                t.alias.as_ref()
            }
            _ => None,
        });
        let Some(target) = alias_target else {
            return imported_struct_type(module, def_id, name);
        };
        // A cycle is reported by the declaring module's own check.
        if self.alias_depth >= 32 {
            return Type::Unknown;
        }
        self.alias_depth += 1;
        let ty = self.imported_type_ref_to_type(target, module);
        self.alias_depth -= 1;
        ty
    }

    fn named_type_in_module(&mut self, name: &str, module: &corvid_resolve::ResolvedModule) -> Type {
        let declared = module
            .resolved
            .symbols
            .lookup_def(name)
            .is_some_and(|id| module.resolved.symbols.get(id).kind == corvid_resolve::DeclKind::Type);
        if let Some(known) = Type::builtin_named(name, declared) {
            return known;
        }
        match module.resolved.symbols.lookup_def(name) {
            Some(def_id)
                if matches!(
                    module.resolved.symbols.get(def_id).kind,
                    corvid_resolve::DeclKind::Type
                ) =>
            {
                self.imported_named_type(module, def_id, name)
            }
            _ => Type::Unknown,
        }
    }

    fn generic_type_ref_to_type(
        &mut self,
        name: &str,
        args: &[TypeRef],
        span: corvid_ast::Span,
        context: TypeContext<'_>,
    ) -> Type {
        let resolve_arg = |checker: &mut Self, arg: &TypeRef| match context {
            TypeContext::Root => checker.type_ref_to_type(arg),
            TypeContext::Imported(module) => checker.imported_type_ref_to_type(arg, module),
        };

        match name {
            "List" | "Stream" | "Option" | "Grounded" | "Tainted" | "Uncertain" | "Partial" | "ResumeToken"
            | "Upload" | "Page" | "Response" | "Conflict" | "Ranked" => {
                if args.len() != 1 {
                    if matches!(context, TypeContext::Root) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::GenericArityMismatch {
                                name: name.to_string(),
                                expected: 1,
                                got: args.len(),
                            },
                            span,
                        ));
                    }
                    return Type::Unknown;
                }
                let inner = Box::new(resolve_arg(self, &args[0]));
                match name {
                    "List" => Type::List(inner),
                    "Stream" => Type::Stream(inner),
                    "Option" => Type::Option(inner),
                    // A grounded value carries its confidence in its
                    // grounding, so the two are never nested.
                    "Grounded" if matches!(*inner, Type::Uncertain(_)) => {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::UncertainNotWritableHere {
                                place: "inside `Grounded<...>`: a grounded value carries its confidence in its grounding, so write `Grounded<T>`".into(),
                            },
                            span,
                        ));
                        Type::Grounded(Box::new(inner.certain().clone()))
                    }
                    "Grounded" => Type::Grounded(inner),
                    "Tainted" => Type::Tainted(inner),
                    // Confidence on values CV-3b. One wrapper, written
                    // around the value.
                    "Uncertain" => match *inner {
                        Type::Grounded(_) | Type::Uncertain(_) => {
                            let around = match *inner {
                                Type::Grounded(_) => "around `Grounded<T>`: a grounded value carries its confidence in its grounding, so write `Grounded<T>`",
                                _ => "around `Uncertain<T>`: a value has one confidence",
                            };
                            self.errors.push(TypeError::new(
                                TypeErrorKind::UncertainNotWritableHere { place: around.into() },
                                span,
                            ));
                            *inner
                        }
                        _ => Type::Uncertain(inner),
                    },
                    "Partial" => Type::Partial(inner),
                    "ResumeToken" => Type::ResumeToken(inner),
                    "Upload" => Type::Upload(inner),
                    "Page" => Type::Page(inner),
                    "Response" => Type::Response(inner),
                    // A written conflict can be any of its cases.
                    "Conflict" => Type::Conflict(inner, crate::types::ConflictCases::ALL),
                    "Ranked" => Type::Ranked(inner),
                    _ => unreachable!(),
                }
            }
            // `Embedding<text_small>`: the argument names a declared model,
            // whose `embeds: N` is the vector's length.
            "Embedding" => {
                let [corvid_ast::TypeRef::Named { name: model, .. }] = args else {
                    if matches!(context, TypeContext::Root) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::EmbeddingModelInvalid {
                                got: args.iter().map(|arg| arg.source_text()).collect::<Vec<_>>().join(", "),
                                reason: "its one argument is the name of a declared model".into(),
                            },
                            span,
                        ));
                    }
                    return Type::Unknown;
                };
                // Narrowed: an imported module's embedding type is read from
                // the importer's names, so it is unknown here for now;
                // widening it to the module's own model is on the roadmap.
                match context {
                    TypeContext::Root => self.embedding_type(model),
                    TypeContext::Imported(module) => self.imported_embedding_type(model, module),
                }
            }
            "Map" => {
                if args.len() != 2 {
                    if matches!(context, TypeContext::Root) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::GenericArityMismatch {
                                name: name.to_string(),
                                expected: 2,
                                got: args.len(),
                            },
                            span,
                        ));
                    }
                    return Type::Unknown;
                }
                Type::Map(
                    Box::new(resolve_arg(self, &args[0])),
                    Box::new(resolve_arg(self, &args[1])),
                )
            }
            "Result" => {
                if args.len() != 2 {
                    if matches!(context, TypeContext::Root) {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::GenericArityMismatch {
                                name: name.to_string(),
                                expected: 2,
                                got: args.len(),
                            },
                            span,
                        ));
                    }
                    return Type::Unknown;
                }
                Type::Result(
                    Box::new(resolve_arg(self, &args[0])),
                    Box::new(resolve_arg(self, &args[1])),
                )
            }
            _ => {
                // Slice 45q leniency hardening: an unknown generic
                // head is an ERROR (it used to silently become
                // `Type::Unknown`, which is assignable to
                // everything). Only in root context — imported
                // modules are validated by their own check.
                if matches!(context, TypeContext::Root) {
                    const HEADS: [&str; 12] = [
                        "List",
                        "Map",
                        "Option",
                        "Result",
                        "Stream",
                        "Weak",
                        "Grounded",
                        "Partial",
                        "ResumeToken",
                        "Upload",
                        "Page",
                        "Ranked",
                    ];
                    let suggestion = HEADS
                        .iter()
                        .find(|h| corvid_ast::spelling::edit_distance(&h.to_lowercase(), &name.to_lowercase()) <= 2)
                        .map(|h| h.to_string());
                    self.errors.push(TypeError::new(
                        TypeErrorKind::UnknownGenericHead {
                            name: name.to_string(),
                            suggestion,
                        },
                        span,
                    ));
                }
                Type::Unknown
            }
        }
    }
}

#[derive(Clone, Copy)]
enum TypeContext<'a> {
    Root,
    Imported(&'a corvid_resolve::ResolvedModule),
}

fn imported_struct_type(
    module: &corvid_resolve::ResolvedModule,
    def_id: corvid_resolve::DefId,
    name: &str,
) -> Type {
    Type::ImportedStruct(ImportedStructType {
        module_path: module.path.to_string_lossy().into_owned(),
        def_id,
        name: name.to_string(),
    })
}

fn imported_module_alias_target<'a>(
    module: &corvid_resolve::ResolvedModule,
    modules: &'a corvid_resolve::ModuleResolution,
    alias: &str,
) -> Option<&'a corvid_resolve::ResolvedModule> {
    let import = module.file.decls.iter().find_map(|decl| match decl {
        corvid_ast::Decl::Import(import)
            if matches!(
                import.source,
                corvid_ast::ImportSource::Corvid
                    | corvid_ast::ImportSource::RemoteCorvid
                    | corvid_ast::ImportSource::PackageCorvid
            ) && import.alias.as_ref().is_some_and(|a| a.name == alias) =>
        {
            Some(import)
        }
        _ => None,
    })?;
    let child = match import.source {
        corvid_ast::ImportSource::Corvid => {
            corvid_resolve::resolve_import_path(&module.path, &import.module)
        }
        corvid_ast::ImportSource::RemoteCorvid => {
            corvid_resolve::remote_import_path(&import.module)
        }
        corvid_ast::ImportSource::PackageCorvid => {
            corvid_resolve::remote_import_path(&import.module)
        }
        corvid_ast::ImportSource::Python | corvid_ast::ImportSource::Model => return None,
    };
    modules.lookup_by_path(&child)
}



/// A declared model's embedding type: its `embeds: N` length and its
/// identity from `provider:` and `name:`; `None` when it is not an
/// embedding model.
fn declared_embedding(declared: &corvid_ast::ModelDecl) -> Option<crate::EmbeddingOf> {
    let name_of = |key: &str| {
        declared.fields.iter().find_map(|field| match &field.value {
            corvid_ast::DimensionValue::Name(value) if field.name.name == key => Some(value.clone()),
            _ => None,
        })
    };
    let dimension = declared.fields.iter().find_map(|field| match &field.value {
        corvid_ast::DimensionValue::Number(n) if field.name.name == "embeds" && *n >= 1.0 && n.fract() == 0.0 && *n <= u32::MAX as f64 => Some(*n as u32),
        _ => None,
    })?;
    let identity = match (name_of("provider"), name_of("name")) {
        (Some(provider), Some(model_id)) => corvid_models::embedding_model_identity(&provider, &model_id),
        // No provider says which model, so the declaration is its own model.
        _ => format!("declared:{}", declared.name.name),
    };
    Some(crate::EmbeddingOf { model: declared.name.name.clone(), dimension, identity })
}

/// An imported sentence-transformers folder's embedding type: its length
/// and the identity its vectors carry, the folder's files' SHA-256.
pub(super) fn local_embedding(name: &str, dimension: u32, sha256: &str) -> crate::EmbeddingOf {
    crate::EmbeddingOf {
        model: name.to_string(),
        dimension,
        identity: corvid_models::embedding_model_identity(corvid_models::LOCAL_EMBEDDING_PROVIDER, sha256),
    }
}
