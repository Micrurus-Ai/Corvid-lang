//! Qualified imported call checking.
//!
//! `call.rs` owns ordinary call-shape dispatch. This module owns the
//! import-specific branch for `alias.member(args)`: validating that
//! `alias` is a Corvid import, resolving the public export, checking
//! arguments in the imported module's type context, and recording the
//! imported target for IR lowering.

use super::{Checker, ImportedCallKind, ImportedCallTarget};
use crate::effects::{ComposedProfile, EffectRegistry};
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::types::{ImportedStructType, Type};
use corvid_ast::{AgentAttribute, Decl, Effect, Expr, Ident, Param, Span, WeakEffect};
use corvid_resolve::{Binding, DeclKind, DefId, ModuleLookup, ResolvedModule};

/// Whether `path` is the bundled `std:ui`, as the module resolution names it.
pub(super) fn is_std_ui(path: &std::path::Path) -> bool {
    path == std::path::Path::new("<corvid:std>").join("ui.cor")
}

impl<'a> Checker<'a> {
    /// `other.Red`, `other.Shade(3)`, `other.LIMIT`, `mock other.lookup`
    /// with `other` declared nowhere: only an import could stand there,
    /// so the file lacks it, and each such use is told so once. The
    /// resolver gathers them and does not report them itself; where the
    /// checker meets one later, the alias has no binding and nothing
    /// more is said.
    pub(super) fn report_aliases_declared_nowhere(&mut self, uses: &[(String, Span)]) {
        for (alias, span) in uses {
            self.errors.push(TypeError::new(TypeErrorKind::UnknownImportAlias { alias: alias.clone() }, *span));
        }
    }

    pub(super) fn validate_python_import_effects(&mut self, file: &corvid_ast::File) {
        for decl in &file.decls {
            let Decl::Import(import) = decl else { continue };
            if !matches!(import.source, corvid_ast::ImportSource::Python) {
                continue;
            }
            if import.effect_row.effects.is_empty() {
                self.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::EffectConstraintViolation {
                        agent: format!("python import `{}`", import.module),
                        dimension: "effects".to_string(),
                        message: "Python imports must declare their host capabilities with `effects: ...`; use `effects: unsafe` only as an explicit review escape hatch".to_string(),
                    },
                    import.span,
                    "effect_row.import_boundary",
                ));
                continue;
            }
            if import
                .effect_row
                .effects
                .iter()
                .any(|effect| effect.name.name == "unsafe")
            {
                self.warnings.push(TypeWarning::new(
                    TypeWarningKind::UnsafePythonImport {
                        module: import.module.clone(),
                        message: "dynamic Python code can access capabilities the compiler cannot inspect".to_string(),
                    },
                    import.effect_row.span,
                ));
            }
        }
    }

    pub(super) fn validate_import_use_items(&mut self, file: &corvid_ast::File) {
        let Some(modules) = self.module_resolution else {
            return;
        };
        for decl in &file.decls {
            let Decl::Import(import) = decl else { continue };
            if !matches!(
                import.source,
                corvid_ast::ImportSource::Corvid
                    | corvid_ast::ImportSource::RemoteCorvid
                    | corvid_ast::ImportSource::PackageCorvid
            ) {
                continue;
            }
            if let Some(module) = modules.lookup_root_import(&import.module) {
                self.validate_import_requirements(import, module);
            }
            let module_label = import
                .alias
                .as_ref()
                .map(|alias| alias.name.clone())
                .unwrap_or_else(|| import.module.clone());
            for item in &import.use_items {
                let lifted = item
                    .alias
                    .as_ref()
                    .map(|alias| alias.name.clone())
                    .unwrap_or_else(|| item.name.name.clone());
                if modules.lookup_imported_use(&lifted).is_none() {
                    // What the name is in the imported file decides what is
                    // said: a table (never importable), a variant (it comes
                    // with its type), a declaration that is not `public`, or
                    // no declaration at all.
                    let name = item.name.name.clone();
                    let imported = modules.lookup_root_import(&import.module);
                    let is_table = imported.is_some_and(|module| {
                        module.file.decls.iter().any(|decl| matches!(decl, Decl::Table(table) if table.name().name == name))
                    });
                    let is_declared = imported.is_some_and(|module| module.resolved.symbols.lookup_def(&name).is_some());
                    let variant_of = imported.and_then(|module| {
                        module.file.decls.iter().find_map(|decl| match decl {
                            Decl::Type(ty) if ty.variants.iter().any(|variant| variant.name.name == name) => Some(ty.name.name.clone()),
                            _ => None,
                        })
                    });
                    let kind = if is_table {
                        TypeErrorKind::ImportedNameIsATable { module: module_label.clone(), name }
                    } else if let Some(type_name) = variant_of {
                        let type_is_used = import.use_items.iter().any(|item| item.name.name == type_name);
                        TypeErrorKind::ImportedNameIsAVariant { name, type_name, type_is_used }
                    } else if is_declared {
                        TypeErrorKind::ImportedDeclIsPrivate { alias: module_label.clone(), name }
                    } else {
                        TypeErrorKind::UnknownImportMember { alias: module_label.clone(), name }
                    };
                    self.errors.push(TypeError::new(kind, item.span));
                }
            }
        }
    }

    /// Says that `name`, which a `use` list lifts into this file, names
    /// nothing in the module it is lifted from, at one place it is read.
    /// The import line has said so already (`validate_import_use_items`),
    /// and that one error is the whole of it: a second at every place the
    /// name is read only repeats it. So this adds an error only when the
    /// import line gave none, and names the module as the import does.
    pub(super) fn report_unresolved_use(&mut self, name: &str, span: Span) {
        let lifted_by = self.file.decls.iter().find_map(|decl| {
            let Decl::Import(import) = decl else { return None };
            let item = import.use_items.iter().find(|item| item.alias.as_ref().map_or(&item.name.name, |alias| &alias.name) == name)?;
            let module = import.alias.as_ref().map_or_else(|| import.module.clone(), |alias| alias.name.clone());
            Some((module, item.name.name.clone()))
        });
        let (module, declared_as) = lifted_by.unwrap_or_else(|| ("this file's imports".to_string(), name.to_string()));
        let said = self.errors.iter().any(|error| match &error.kind {
            TypeErrorKind::UnknownImportMember { name, .. }
            | TypeErrorKind::ImportedDeclIsPrivate { name, .. }
            | TypeErrorKind::ImportedNameIsATable { name, .. }
            | TypeErrorKind::ImportedNameIsAVariant { name, .. } => *name == declared_as,
            _ => false,
        });
        if !said {
            self.errors.push(TypeError::new(TypeErrorKind::UnknownImportMember { alias: module, name: declared_as }, span));
        }
    }

    fn validate_import_requirements(
        &mut self,
        import: &corvid_ast::ImportDecl,
        module: &ResolvedModule,
    ) {
        for attr in &import.required_attributes {
            match attr {
                AgentAttribute::Deterministic { .. } => {
                    self.validate_import_requires_deterministic(import, module);
                }
                AgentAttribute::Replayable { .. } => {
                    self.validate_import_requires_replayable(import, module);
                }
                AgentAttribute::Wrapping { .. } => {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::EffectConstraintViolation {
                            agent: format!("import `{}`", import.module),
                            dimension: "wrapping".to_string(),
                            message: "`@wrapping` is an agent execution mode and cannot be required at an import boundary".to_string(),
                        },
                        import.span,
                        "effect_row.import_boundary",
                    ));
                }
                AgentAttribute::Retry { .. } | AgentAttribute::Idempotency { .. } => {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::EffectConstraintViolation {
                            agent: format!("import `{}`", import.module),
                            dimension: attr.name().to_string(),
                            message: format!(
                                "`@{}` is a durable-job policy on the agent itself and cannot be required at an import boundary",
                                attr.name()
                            ),
                        },
                        import.span,
                        "effect_row.import_boundary",
                    ));
                }
                AgentAttribute::GroundedPure { .. } => {
                    // Provenance Propagation slice 8: front end only.
                    // Cross-module composition for `@grounded_pure`
                    // (R5 attribute-composition matrix) is slice 9's
                    // work — the proof has to land before the import
                    // boundary can meaningfully enforce that an
                    // imported agent satisfies the same no-laundering
                    // contract. Until then, requiring `@grounded_pure`
                    // on an import parses but is not checked.
                }
            }
        }
        if import.required_constraints.is_empty() {
            return;
        }
        // Each exported agent's effects, by the analysis an agent's own
        // constraints are held to: through the calls it makes by name, as
        // a method and into the modules it imports. The module's published
        // summary is made from the same analysis.
        let Some(modules) = self.module_resolution else { return };
        let config = self.root_imports.and_then(|root| root.config);
        let profiles: Vec<(String, ComposedProfile)> =
            crate::effects::module_agent_effects(module, &modules.all_modules, config)
                .into_iter()
                .filter(|summary| module.exports.contains_key(&summary.agent_name))
                .map(|summary| (summary.agent_name, summary.composed))
                .collect();
        let effect_decls = module
            .file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Effect(effect) => Some(effect.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let registry = EffectRegistry::from_decls(&effect_decls);
        let mut profiles = profiles;
        profiles.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, profile) in profiles {
            for violation in registry.check_constraints(&profile, &import.required_constraints) {
                let message = violation.to_string();
                self.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::EffectConstraintViolation {
                        agent: format!(
                            "import `{}` exported agent `{}`",
                            import.module, name
                        ),
                        dimension: violation.dimension,
                        message,
                    },
                    import.span,
                    "effect_row.import_boundary",
                ));
            }
        }
    }

    fn validate_import_requires_deterministic(
        &mut self,
        import: &corvid_ast::ImportDecl,
        module: &ResolvedModule,
    ) {
        for export in module.exports.values() {
            match export.kind {
                DeclKind::Tool | DeclKind::Prompt => {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::EffectConstraintViolation {
                            agent: format!("import `{}`", import.module),
                            dimension: "deterministic".to_string(),
                            message: format!(
                                "export `{}` is a {}, which is not deterministic at a module boundary",
                                export.name,
                                match export.kind {
                                    DeclKind::Tool => "tool",
                                    DeclKind::Prompt => "prompt",
                                    _ => "declaration",
                                }
                            ),
                        },
                        import.span,
                        "effect_row.import_boundary",
                    ));
                }
                DeclKind::Agent => {
                    let deterministic = matches!(imported_decl(module, export.def_id),
                        Some(Decl::Agent(agent)) if AgentAttribute::is_deterministic(&agent.attributes));
                    if !deterministic {
                        self.errors.push(TypeError::with_guarantee(
                            TypeErrorKind::EffectConstraintViolation {
                                agent: format!(
                                    "import `{}` exported agent `{}`",
                                    import.module, export.name
                                ),
                                dimension: "deterministic".to_string(),
                                message: "exported agent is not marked `@deterministic`"
                                    .to_string(),
                            },
                            import.span,
                            "effect_row.import_boundary",
                        ));
                    }
                }
                _ => {}
            }
        }
    }

    fn validate_import_requires_replayable(
        &mut self,
        import: &corvid_ast::ImportDecl,
        module: &ResolvedModule,
    ) {
        for export in module.exports.values() {
            if export.kind != DeclKind::Agent {
                continue;
            }
            let replayable = matches!(imported_decl(module, export.def_id),
                Some(Decl::Agent(agent)) if AgentAttribute::is_replayable(&agent.attributes));
            if !replayable {
                self.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::EffectConstraintViolation {
                        agent: format!(
                            "import `{}` exported agent `{}`",
                            import.module, export.name
                        ),
                        dimension: "replayable".to_string(),
                        message: "exported agent is not marked `@replayable` or `@deterministic`"
                            .to_string(),
                    },
                    import.span,
                    "effect_row.import_boundary",
                ));
            }
        }
    }

    pub(super) fn imported_fn_value(&mut self, module: &ResolvedModule, id: DefId, span: Span) -> Option<Type> {
        let Decl::Fn(f) = imported_decl(module, id)? else { return None };
        self.imported_calls.insert(span, ImportedCallTarget {
            module_path: module.path.to_string_lossy().into_owned(),
            def_id: id,
            name: f.name.name.clone(),
            kind: ImportedCallKind::Agent,
        });
        Some(Type::Function {
            params: f.params.iter().map(|p| self.imported_type_ref_to_type(&p.ty, module)).collect(),
            ret: Box::new(self.imported_type_ref_to_type(&f.return_ty, module)),
            effect: Effect::Safe,
            has_effects: false,
        })
    }

    pub(super) fn check_imported_use_call(
        &mut self,
        def_id: DefId,
        name: &str,
        args: &[Expr],
        callee_span: Span,
        call_span: Span,
    ) -> Type {
        let Some(modules) = self.module_resolution else {
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Type::Unknown;
        };
        let Some(target) = modules.lookup_imported_use(name) else {
            for arg in args {
                let _ = self.check_expr(arg);
            }
            self.report_unresolved_use(name, callee_span);
            return Type::Unknown;
        };
        let Some(module) = modules.lookup_by_path(&target.module_path) else {
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Type::Unknown;
        };
        let kind = match target.export.kind {
            DeclKind::Type => ImportedCallKind::Type,
            DeclKind::Tool => ImportedCallKind::Tool,
            DeclKind::Prompt => ImportedCallKind::Prompt,
            DeclKind::Agent | DeclKind::Fn => ImportedCallKind::Agent,
            _ => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                return Type::Unknown;
            }
        };
        self.imported_calls.insert(
            callee_span,
            ImportedCallTarget {
                module_path: target.module_path.to_string_lossy().into_owned(),
                def_id: target.export.def_id,
                name: target.export.name.clone(),
                kind,
            },
        );
        let _ = def_id;
        // Each diagnostic of the call names it as the file wrote it, and,
        // when that is another name (`use nightly as overnight`), says what
        // it stands for, so the reader is never pointed at a name their
        // file does not contain.
        let stands_for = (name != target.export.name)
            .then(|| self.what_a_use_name_stands_for(name, target.export.kind, &target.export.name));
        let (errors_before, warnings_before) = (self.errors.len(), self.warnings.len());
        let result = self.check_imported_decl_call(
            module,
            target.export.def_id,
            target.export.kind,
            &target.export.name,
            name,
            args,
            call_span,
        );
        if let Some(sentence) = stands_for {
            let named = format!("`{name}`");
            for error in &mut self.errors[errors_before..] {
                if error.stands_for.is_none() && error.message().contains(&named) {
                    error.stands_for = Some(sentence.clone());
                }
            }
            for warning in &mut self.warnings[warnings_before..] {
                if warning.stands_for.is_none() && warning.message().contains(&named) {
                    warning.stands_for = Some(sentence.clone());
                }
            }
        }
        self.note_grounded_imported_call(callee_span, target.export.kind, &result);
        result
    }

    /// "`overnight` is the agent `nightly` from `./jobs`": what `written`,
    /// a name a `use ... as` brought in, stands for, in the words the
    /// import line has.
    fn what_a_use_name_stands_for(&self, written: &str, kind: DeclKind, declared: &str) -> String {
        let from = self.file.decls.iter().find_map(|decl| match decl {
            Decl::Import(import)
                if import
                    .use_items
                    .iter()
                    .any(|item| item.alias.as_ref().is_some_and(|alias| alias.name == written)) =>
            {
                Some(import.module.clone())
            }
            _ => None,
        });
        let word = decl_word(kind);
        match from {
            Some(module) => format!("`{written}` is the {word} `{declared}` from `{module}`"),
            None => format!("`{written}` is the {word} `{declared}`"),
        }
    }

    pub(super) fn check_imported_call(
        &mut self,
        target: &Expr,
        field: &Ident,
        args: &[Expr],
        callee_span: Span,
        call_span: Span,
    ) -> Option<Type> {
        let Expr::Ident { name: alias, .. } = target else {
            return None;
        };
        let Some(Binding::Decl(alias_def)) = self.bindings.get(&alias.span) else {
            return None;
        };
        if !matches!(self.symbols.get(*alias_def).kind, DeclKind::Import) {
            return None;
        }

        if let Some(loaded) = self.models.and_then(|models| models.declaration(&alias.name)) {
            let model = alias.name.clone();
            return Some(self.check_model_member_call(&model, loaded, field, args, call_span));
        }
        let import_span = self.symbols.get(*alias_def).span;
        if field.name == "stream" && self.file.decls.iter().any(|decl| matches!(decl,
            Decl::Import(import) if import.span == import_span && import.module == "std:ui"
                && import.source == corvid_ast::ImportSource::Corvid))
        {
            return Some(self.check_stream_view(alias, *alias_def, args, callee_span));
        }
        if let Some(import) = self.file.decls.iter().find_map(|decl| match decl {
            Decl::Import(import)
                if import.span == import_span && matches!(import.source, corvid_ast::ImportSource::Python) =>
            {
                Some(import)
            }
            _ => None,
        }) {
            if let Some(signature) = import.python_functions.iter().find(|f| f.name.name == field.name) {
                let callee = format!("{}.{}", alias.name, field.name);
                return Some(self.check_external_call(&callee, &signature.params, Effect::Safe,
                    &import.effect_row, &signature.return_ty, args, call_span, None));
            }
            self.errors.push(TypeError::new(
                TypeErrorKind::DirectPythonCallUnsupported {
                    module: import.module.clone(),
                    member: field.name.clone(),
                },
                callee_span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Some(Type::Unknown);
        }

        let Some(modules) = self.module_resolution else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ImportsNotLoaded {
                    alias: alias.name.clone(),
                    name: field.name.clone(),
                },
                callee_span,
            ));
            for arg in args {
                let _ = self.check_expr(arg);
            }
            return Some(Type::Unknown);
        };

        // `lib.Shade(3)`: a variant of a public sum type of the module.
        if let Some((found, target)) = self.variant_in_module(&alias.name, &field.name) {
            self.imported_calls.insert(callee_span, target);
            return Some(self.check_variant_fields(found, &field.name, args));
        }

        match modules.lookup_member(&alias.name, &field.name) {
            ModuleLookup::Found { module, export } => {
                let target = ImportedCallTarget {
                    module_path: module.path.to_string_lossy().into_owned(),
                    def_id: export.def_id,
                    name: export.name.clone(),
                    kind: match export.kind {
                        DeclKind::Type => ImportedCallKind::Type,
                        DeclKind::Tool => ImportedCallKind::Tool,
                        DeclKind::Prompt => ImportedCallKind::Prompt,
                        DeclKind::Agent | DeclKind::Fn => ImportedCallKind::Agent,
                        _ => {
                            for arg in args {
                                let _ = self.check_expr(arg);
                            }
                            return Some(Type::Unknown);
                        }
                    },
                };
                self.imported_calls.insert(callee_span, target);
                let result = self.check_imported_decl_call(
                    module, export.def_id, export.kind, &export.name, &export.name, args, call_span,
                );
                self.note_grounded_imported_call(callee_span, export.kind, &result);
                Some(result)
            }
            ModuleLookup::UnknownAlias => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownImportAlias {
                        alias: alias.name.clone(),
                    },
                    callee_span,
                ));
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Some(Type::Unknown)
            }
            ModuleLookup::Private => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ImportedDeclIsPrivate {
                        alias: alias.name.clone(),
                        name: self.private_member_name(&alias.name, &field.name),
                    },
                    callee_span,
                ));
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Some(Type::Unknown)
            }
            ModuleLookup::UnknownMember => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownImportMember {
                        alias: alias.name.clone(),
                        name: field.name.clone(),
                    },
                    callee_span,
                ));
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Some(Type::Unknown)
            }
        }
    }

    /// Record a call into a module as a source when its result is
    /// grounded: a tool, prompt or agent, whose grounding its own module
    /// declares and proves.
    fn note_grounded_imported_call(&mut self, callee_span: Span, kind: DeclKind, result: &Type) {
        if matches!(kind, DeclKind::Tool | DeclKind::Prompt | DeclKind::Agent)
            && matches!(result.untainted(), Type::Grounded(_))
        {
            self.grounded_imported_calls.insert(callee_span);
        }
    }

    /// A call of the module's `name`, which the file wrote as `written`
    /// (the same name, or the one a `use ... as` gave it). Diagnostics say
    /// `written`; what the call means (its approval label, the type it
    /// builds) goes by `name`.
    #[allow(clippy::too_many_arguments)]
    fn check_imported_decl_call(
        &mut self,
        module: &ResolvedModule,
        def_id: DefId,
        kind: DeclKind,
        name: &str,
        written: &str,
        args: &[Expr],
        span: Span,
    ) -> Type {
        self.warn_if_retired(written, imported_decl(module, def_id), span);
        match kind {
            DeclKind::Tool => {
                let Some(Decl::Tool(tool)) = imported_decl(module, def_id) else {
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Unknown;
                };
                // The one check a tool call has, with the tool's types
                // and effects read in the module that declares it.
                self.check_external_call_written_as(
                    name, written, &tool.params, tool.effect, &tool.effect_row, &tool.return_ty, args, span, Some(module),
                )
            }
            DeclKind::Prompt => {
                let Some(Decl::Prompt(prompt)) = imported_decl(module, def_id) else {
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Unknown;
                };
                let arg_types = self.check_args_collecting_types(written, &prompt.params, args, true, Some(module));
                self.callee_reads_confidence(args);
                self.bump_effect(WeakEffect::Llm);
                let ret = self.imported_type_ref_to_type(&prompt.return_ty, module);
                self.prompt_answer_type(&prompt.effect_row, ret, &arg_types, self.registry_of(Some(module)))
            }
            DeclKind::Fn => {
                let Some(Decl::Fn(function)) = imported_decl(module, def_id) else {
                    return Type::Unknown;
                };
                self.check_args_against_imported_params(written, &function.params, args, module);
                if is_std_ui(&module.path) {
                    self.check_bound_control(&function.name.name, args);
                }
                self.imported_type_ref_to_type(&function.return_ty, module)
            }
            DeclKind::Agent => {
                let Some(Decl::Agent(agent)) = imported_decl(module, def_id) else {
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Unknown;
                };
                self.check_args_against_imported_params(written, &agent.params, args, module);
                // Tainted methods TM-1: a branch an untrusted value chose
                // may not reach an approval-requiring call through an
                // agent it calls, in this file or another.
                if self.untrusted_branch.is_some()
                    && self.root_imports.is_some_and(|imports| {
                        crate::effects::module_callee_needs_approval(module, &agent.name.name, DeclKind::Agent, imports)
                    })
                {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::UntrustedBranchDangerousCall { callee: written.to_string(), through: None },
                        span,
                        "taint.untrusted_cannot_reach_dangerous",
                    ));
                }
                self.bump_effect(WeakEffect::ToolCall);
                self.bump_effect(WeakEffect::Llm);
                self.bump_effect(WeakEffect::Approve);
                let registry = self.registry_of(Some(module));
                let ret = self.imported_type_ref_to_type(&agent.return_ty, module);
                let ret = self.ground_if_effect_grounded(&agent.effect_row, ret, registry);
                self.taint_if_effect_untrusted(&agent.effect_row, ret, registry)
            }
            DeclKind::Type => {
                let Some(Decl::Type(ty)) = imported_decl(module, def_id) else {
                    for arg in args {
                        let _ = self.check_expr(arg);
                    }
                    return Type::Unknown;
                };
                if args.len() != ty.fields.len() {
                    self.errors.push(TypeError::new(
                        TypeErrorKind::ArityMismatch {
                            callee: written.to_string(),
                            expected: ty.fields.len(),
                            got: args.len(),
                        },
                        args.first().map(|arg| arg.span()).unwrap_or(ty.span),
                    ));
                }
                for (i, arg) in args.iter().enumerate() {
                    if let Some(field) = ty.fields.get(i) {
                        let field_ty = self.imported_type_ref_to_type(&field.ty, module);
                        let arg_ty = self.check_expr_as(arg, Some(&field_ty));
                        if !arg_ty.is_assignable_to(&field_ty) {
                            self.errors.push(TypeError::new(
                                self.mismatch(&field_ty, &arg_ty, format!("field `{}` of `{written}`", field.name.name)),
                                arg.span(),
                            ));
                        }
                        self.record_if_grounded_coercion(&arg_ty, &field_ty, arg.span());
                    } else {
                        let _ = self.check_expr(arg);
                    }
                }
                Type::ImportedStruct(ImportedStructType {
                    module_path: module.path.to_string_lossy().into_owned(),
                    def_id,
                    name: name.to_string(),
                })
            }
            _ => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                Type::Unknown
            }
        }
    }

    fn check_args_against_imported_params(
        &mut self,
        callee_name: &str,
        params: &[Param],
        args: &[Expr],
        module: &ResolvedModule,
    ) {
        if params.len() != args.len() {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: callee_name.to_string(),
                    expected: params.len(),
                    got: args.len(),
                },
                args.first()
                    .map(|arg| arg.span())
                    .unwrap_or(Span::new(0, 0)),
            ));
        }
        for (i, arg) in args.iter().enumerate() {
            if let Some(param) = params.get(i) {
                let param_ty = self.imported_type_ref_to_type(&param.ty, module);
                let arg_ty = self.check_expr_as(arg, Some(&param_ty));
                if !arg_ty.is_assignable_to(&param_ty) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&param_ty, &arg_ty, format!("argument {} to `{callee_name}`", i + 1)),
                        arg.span(),
                    ));
                }
                self.record_if_grounded_coercion(&arg_ty, &param_ty, arg.span());
            } else {
                let _ = self.check_expr(arg);
            }
        }
    }
}

/// The word a sentence uses for a declaration of `kind`: the keyword that
/// declares it (`calc` for a function), else the word every message uses
/// (`DeclKind::label`).
pub(super) fn decl_word(kind: DeclKind) -> &'static str {
    match kind {
        DeclKind::Fn => "calc",
        kind => kind.label(),
    }
}

pub(super) fn imported_decl<'a>(module: &'a ResolvedModule, def_id: DefId) -> Option<&'a Decl> {
    module.file.decls.iter().find(|decl| {
        let name = match decl {
            Decl::Type(decl) => &decl.name.name,
            Decl::Tool(decl) => &decl.name.name,
            Decl::Prompt(decl) => &decl.name.name,
            Decl::Agent(decl) => &decl.name.name,
            Decl::Fn(decl) => &decl.name.name,
            _ => return false,
        };
        module
            .resolved
            .symbols
            .lookup_def(name)
            .is_some_and(|candidate| candidate == def_id)
    })
}
