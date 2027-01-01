//! The type checker and effect checker.
//!
//! Walks a parsed, resolved `File` and:
//!   * assigns a `Type` to every expression (side table, keyed by span)
//!   * validates call arities and parameter/return compatibility
//!   * enforces the approve-before-dangerous invariant
//!
//! See `ARCHITECTURE.md` §6.

use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::effects::MethodCalls;
use crate::types::Type;
use corvid_ast::{
    AgentDecl, Decl, Effect, ExtendMethodKind, File, FixtureDecl, ModelDecl, Param, PromptDecl,
    Span, ToolDecl, TypeDecl, WeakEffect, WeakEffectRow,
};
use corvid_resolve::{
    resolver::MethodEntry, Binding, DefId, LocalId, ReplayPatternBinding, Resolved, SymbolTable,
};
use std::collections::{HashMap, HashSet};

fn file_top_span(file: &File) -> Span {
    file.span
}

/// Output of the type checker.
#[derive(Debug, Clone)]
pub struct Checked {
    /// Type assigned to each expression, keyed by the expression's span.
    pub types: HashMap<Span, Type>,
    /// Type assigned to each local binding visible in the checked file.
    pub local_types: HashMap<LocalId, Type>,
    /// All errors found. Reporting continues past each error.
    pub errors: Vec<TypeError>,
    /// Non-fatal diagnostics.
    pub warnings: Vec<TypeWarning>,
    /// Stream widget markup compiled for a checked std:ui.stream call, keyed by its callee span.
    pub stream_views: HashMap<Span, String>,
    /// The record each blank form, `form_for(target, label)`, draws its
    /// controls from, keyed by the callee's span: the one resolution of
    /// the target, which lowering reads and never repeats. A record of
    /// this module or one imported from another, as the checker named it;
    /// lowering finds it in the merged program.
    pub blank_forms: HashMap<Span, Type>,
    /// The field each `Type.field.check(value)` asks, keyed by where
    /// `check` is written: the type that declares the field, as the
    /// checker named it, and the field's name. Resolved once, here, and
    /// read by lowering, which finds the type in the merged program.
    pub rule_checks: HashMap<Span, (Type, String)>,
    /// The calc each `where <calc>` refinement runs, keyed by where the
    /// calc's name is written: resolved once, here, and read by lowering.
    pub calc_rules: HashMap<Span, DefId>,
    /// The declared method each `value.name(...)` call reaches, keyed by
    /// where `name` is written: resolved once, here, from the receiver's
    /// type. The effect, cost and approval analyses read it to follow a
    /// method as they follow a call by name.
    pub method_calls: MethodCalls,
    /// Qualified calls that resolved across a `.cor` import boundary,
    /// keyed by the `alias.member` callee expression span. IR lowering
    /// consumes this to emit a direct call to the imported declaration
    /// instead of treating the field access as an indirect value.
    pub imported_calls: HashMap<Span, ImportedCallTarget>,
    /// Spans of value expressions where the legacy `Grounded<T> -> T`
    /// assignability rule (`types.rs:153`) silently coerced a grounded
    /// value into a non-grounded slot — return / let-with-annotation /
    /// yield / call-arg / struct-field-init / control-flow condition.
    /// Provenance Propagation D5 (slice 7): IR lowering reads this set
    /// and inserts an `IrExprKind::UnwrapGrounded` node at each
    /// recorded span, so every silent provenance drop becomes
    /// IR-visible — which is what `@grounded_pure` (slice 9) forbids.
    /// Sound enumeration is the load-bearing property: a missed site
    /// is a silent moat hole.
    pub grounded_coercion_sites: HashSet<Span>,
    /// Every value expression whose type differs from the slot it fills
    /// by an `Uncertain` wrapper, in either direction: an uncertain value
    /// read as its value, or a plain value held as an uncertain one
    /// (confidence on values CV-2). Where the run-time value is unwrapped
    /// or wrapped once confidence has a form of its own (CV-3), and where
    /// the gate rule looks for a confidence lost (CV-5).
    pub confidence_conversion_sites: HashSet<Span>,
    /// The conversion sites where an `Uncertain<T>` is read as a plain
    /// value: the confidence ends there, and lowering marks each so the
    /// run-time value is the plain one. An argument to a tool or a prompt
    /// is not one: the callee's gate or effect reads its confidence.
    pub confidence_dropped_sites: HashSet<Span>,
    /// The type each type reference in this file resolved to, keyed by
    /// the reference's span. Aliases are expanded, including aliases
    /// declared in other modules. IR lowering reads its signature and
    /// field types from here instead of resolving type references a
    /// second time, so the two layers cannot disagree about a type.
    pub type_refs: HashMap<Span, Type>,
    /// The spans of the type references in [`Self::type_refs`] whose
    /// type holds a `Secret`, directly, as a type argument or in a field
    /// of a record it names. The application contract leaves these
    /// positions out, so no client, SDK or frontend is offered a field
    /// a secret would fill.
    pub secret_type_refs: HashSet<Span>,
    /// Each prompt routed to an imported GGUF model, with the template's
    /// own words. Its typed answer's schema is built from the lowered
    /// types, so the driver checks, after lowering, that generation can
    /// be held to it and that its words and the schema fit the context.
    pub local_prompts: Vec<LocalPrompt>,
    /// Each call, by its span, that a test with a `caller:` line makes to
    /// an action directly: called without its `Caller` arguments, which
    /// the test's caller fills in once the action's `requires` admits
    /// them (docs/proposals/a-test-calls-as-a-person.md). Lowering
    /// carries these to the test, and only these calls are decided.
    pub test_caller_calls: HashSet<Span>,
}

/// A prompt routed to an imported GGUF language model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPrompt {
    pub prompt: String,
    /// The name the program imports the model as.
    pub model: String,
    /// The model's name in the prompt's route.
    pub span: Span,
    /// The template's words without its placeholders.
    pub fixed_words: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedCallTarget {
    pub module_path: String,
    pub def_id: DefId,
    pub name: String,
    pub kind: ImportedCallKind,
}

impl ImportedCallTarget {
    /// Whether this is `std:ui`'s `redirect_page`, the page both servers
    /// answer with `303`, whatever name the import gives it.
    pub fn is_redirect_page(&self) -> bool {
        self.name == "redirect_page" && import_call::is_std_ui(std::path::Path::new(&self.module_path))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedCallKind {
    Type,
    /// A variant of the sum type `def_id` names, written `lib.Red` or
    /// `lib.Shade(3)`, in an expression or a pattern.
    Variant { index: u32 },
    Tool,
    Prompt,
    Agent,
}

pub fn typecheck(file: &File, resolved: &Resolved) -> Checked {
    typecheck_with_config(file, resolved, None)
}

/// Typecheck `file` with an explicit cross-file module resolution.
/// Callers that have already loaded + resolved imported `.cor`
/// files via [`corvid_driver::build_module_resolution`] pass the
/// resulting [`ModuleResolution`] here so qualified type
/// references (`alias.TypeName`) can consult it. Callers without
/// imports should use the plain [`typecheck`] or
/// [`typecheck_with_config`] and get the same behavior as before.
pub fn typecheck_with_modules(
    file: &File,
    resolved: &Resolved,
    modules: &corvid_resolve::ModuleResolution,
) -> Checked {
    typecheck_with_everything(file, resolved, None, Some(modules), None)
}

/// Typecheck `file` with both an explicit `corvid.toml` configuration
/// and cross-file module resolution. Production file-backed compiles
/// use this path so custom dimensions and `import "./path" as alias`
/// semantics compose rather than one disabling the other.
pub fn typecheck_with_config_and_modules(
    file: &File,
    resolved: &Resolved,
    config: Option<&crate::config::CorvidConfig>,
    modules: &corvid_resolve::ModuleResolution,
) -> Checked {
    typecheck_with_everything(file, resolved, config, Some(modules), None)
}

/// Typecheck `file` with the model files it imports (B51) opened, so a
/// call to one is typed against the signature its file declares.
pub fn typecheck_with_models(
    file: &File,
    resolved: &Resolved,
    config: Option<&crate::config::CorvidConfig>,
    modules: Option<&corvid_resolve::ModuleResolution>,
    models: &crate::model_table::ModelTable,
) -> Checked {
    typecheck_with_everything(file, resolved, config, modules, Some(models))
}

/// Typecheck `file`, consuming an optional `corvid.toml` configuration.
/// Custom dimensions declared under `[effect-system.dimensions.*]`
/// are merged into the `EffectRegistry` alongside the built-ins.
/// A malformed `corvid.toml` entry surfaces as an
/// `InvalidCustomDimension` type error at the file's top span.
pub fn typecheck_with_config(
    file: &File,
    resolved: &Resolved,
    config: Option<&crate::config::CorvidConfig>,
) -> Checked {
    typecheck_with_everything(file, resolved, config, None, None)
}

fn typecheck_with_everything(
    file: &File,
    resolved: &Resolved,
    config: Option<&crate::config::CorvidConfig>,
    modules: Option<&corvid_resolve::ModuleResolution>,
    models: Option<&crate::model_table::ModelTable>,
) -> Checked {
    // What each imported module's method calls reach, known before any
    // analysis below follows a call into the module.
    let recorded = modules.and_then(|modules| imported_methods::with_imported_method_calls(modules, config));
    let modules = recorded.as_ref().or(modules);
    typecheck_knowing_quiet_agents(file, resolved, config, modules, models, None)
}

/// One check of `file`. `quiet_agents` is `None` on the first: a call of
/// any agent counts as doing something. When that check refuses a function
/// value for its effects, which agents really do nothing can only be told
/// once every body is checked (a method call's target is known only then),
/// so the file is checked once more with them, and that check's answer is
/// the answer. A program with no such refusal is checked once.
fn typecheck_knowing_quiet_agents(
    file: &File,
    resolved: &Resolved,
    config: Option<&crate::config::CorvidConfig>,
    modules: Option<&corvid_resolve::ModuleResolution>,
    models: Option<&crate::model_table::ModelTable>,
    quiet_agents: Option<HashSet<DefId>>,
) -> Checked {
    let second_check = quiet_agents.is_some();
    // Self-trial round 4 gap (Gap A — schedule decls silently dropped):
    // emit a warning for every `schedule` declaration so reviewers
    // know the cron won't fire on v1.0. The IR lowering at
    // `crates/corvid-ir/src/lower.rs:231` silently drops the decl
    // ("until the scheduler runner slice"); without this warning a
    // reviewer writing `schedule "0 9 * * *" zone "America/New_York"
    // -> summarize_yesterday()` gets `ok: src/main.cor — no errors`
    // and confidently expects the cron to fire. The hint points
    // them at the external-cron workaround until the runner ships.
    let mut early_warnings: Vec<crate::errors::TypeWarning> = Vec::new();
    for decl in &file.decls {
        if let Decl::Schedule(sched) = decl {
            early_warnings.push(crate::errors::TypeWarning::new(
                crate::errors::TypeWarningKind::ScheduleNotExecutable {
                    agent: sched.target.name.clone(),
                    cron: sched.cron.clone(),
                },
                sched.span,
            ));
        }
        // `fn` is the spelling before `calc`: still accepted, and said.
        if let Decl::Fn(function) = decl {
            if let Some(keyword) = function.deprecated_fn {
                early_warnings.push(crate::errors::TypeWarning::new(
                    crate::errors::TypeWarningKind::FnKeywordDeprecated { name: function.name.name.clone() },
                    keyword,
                ));
            }
        }
    }

    // Build the effect registry up front. Slice 2b of Provenance
    // Propagation (Design X, D1 part A) needs it *during* the main
    // check pass so `check_*_call` can wrap a `data: grounded`
    // callee's return type to `Grounded<T>`. The post-passes below
    // (analyze_effects, compute_worst_case_cost, check_grounded_returns)
    // reuse the same registry.
    let registry = effect_registry_for(file, modules, config);
    // Each imported module's own registry. A call into a module is judged
    // by the effects that module declares, its private ones included: the
    // root file's registry sees only a module's public effects.
    let module_registries: HashMap<std::path::PathBuf, crate::effects::EffectRegistry> = modules
        .map(|modules| {
            modules
                .all_modules
                .values()
                .map(|module| (module.path.clone(), module_effect_registry(module, &modules.all_modules, config)))
                .collect()
        })
        .unwrap_or_default();
    let effect_decls: Vec<&corvid_ast::EffectDecl> = file
        .decls
        .iter()
        .filter_map(|d| if let Decl::Effect(e) = d { Some(e) } else { None })
        .collect();

    let root_imports = modules.map(|modules| crate::effects::CostImports::for_root(modules, config));
    let mut c = Checker::new(file, resolved, modules, &registry);
    c.module_registries = Some(&module_registries);
    c.root_imports = root_imports.as_ref();
    c.mcp = config.map(|config| &config.mcp);
    c.config_file = config.and_then(|config| config.source.as_deref());
    c.models = models;
    c.quiet_agents = std::cell::RefCell::new(quiet_agents.unwrap_or_default());
    c.warnings.extend(early_warnings);
    c.validate_import_use_items(file);
    c.report_aliases_declared_nowhere(&resolved.aliases_declared_nowhere);
    c.validate_python_import_effects(file);
    c.validate_model_output_names(file);
    c.check_file(file);
    if !second_check && c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::FunctionValueHasEffects { .. })) {
        let quiet = c.agents_that_do_nothing(file);
        if !quiet.is_empty() {
            drop(c);
            return typecheck_knowing_quiet_agents(file, resolved, config, modules, models, Some(quiet));
        }
    }
    c.errors
        .extend(crate::approval_reachability::check_approval_reachability(
            file, resolved, &c.method_calls, root_imports.as_ref(),
        ));
    c.errors.extend(crate::served_questions::check_served_person_questions(file, resolved, root_imports.as_ref(), &c.method_calls));

    for effect in &effect_decls {
        c.check_effect_decl_confidence(effect);
        c.check_irreversible_effect_says_who_decides(effect);
    }

    // Validate config-declared dimensions up-front so malformed entries
    // become surfaceable diagnostics instead of being swallowed by the
    // registry builder. The registry itself still silently skips
    // invalid entries — this is the user-facing channel.
    if let Some(cfg) = config {
        if let Err(err) = cfg.into_dimension_schemas() {
            let (dimension, message) = match &err {
                crate::config::DimensionConfigError::ParseError { message, .. } => {
                    (String::new(), message.clone())
                }
                crate::config::DimensionConfigError::UnknownComposition { dimension, .. }
                | crate::config::DimensionConfigError::UnknownType { dimension, .. }
                | crate::config::DimensionConfigError::BadDefault { dimension, .. }
                | crate::config::DimensionConfigError::CollidesWithBuiltin { dimension } => {
                    (dimension.clone(), err.to_string())
                }
            };
            let span = file_top_span(file);
            c.errors.push(TypeError::new(
                TypeErrorKind::InvalidCustomDimension { dimension, message },
                span,
            ));
        }
    }

    // Dimensional effect analysis: analyze agents against the
    // registry built above, and report non-cost constraint violations.
    if !effect_decls.is_empty()
        || file
            .decls
            .iter()
            .any(|d| matches!(d, Decl::Agent(a) if !a.constraints.is_empty()))
    {
        // Through the program's imports, so a tool called in another module
        // counts toward this agent's constraints.
        let imports = modules.map(|modules| crate::effects::CostImports::for_root(modules, config));
        let summaries = crate::effects::analyze_effects_with_imports(file, resolved, &registry, imports.as_ref(), &c.method_calls);
        for summary in &summaries {
            for violation in &summary.violations {
                if matches!(
                    violation.dimension.as_str(),
                    "cost" | "tokens" | "latency_ms"
                ) {
                    continue;
                }
                // Slice 33Q3: dispatch by dimension so trust-lattice
                // violations anchor to the dedicated
                // `trust.constraint_enforcement` guarantee instead of
                // sharing `effect_row.body_completeness` with every
                // other non-cost dimension. This is what makes
                // `@trust(...)` signable: the registry row's Static +
                // TypeCheck classification requires a tagged
                // diagnostic site (enforced by
                // `every_typecheck_phase_static_guarantee_uses_with_guarantee_constructor`
                // in `corvid-guarantees/src/lib.rs`), and this is
                // that site.
                let guarantee_id = if violation.dimension.as_str() == "trust" {
                    "trust.constraint_enforcement"
                } else {
                    "effect_row.body_completeness"
                };
                c.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::EffectConstraintViolation {
                        agent: summary.agent_name.clone(),
                        dimension: violation.dimension.clone(),
                        message: violation.to_string(),
                    },
                    violation.span,
                    guarantee_id,
                ));
            }
        }
    }

    // Capability routing ranks candidates by price, so a declared candidate
    // with no price is refused rather than ranked as free (declared model
    // routing DM-1).
    for (prompt, model) in model_prices::unpriced_routing_candidates(file) {
        let required = prompt.capability_required.as_ref().expect("a routing prompt names its capability");
        c.errors.push(TypeError::new(
            TypeErrorKind::RoutingCandidateUnpriced { prompt: prompt.name.name.clone(), model: model.name.name.clone(), capability: required.name.clone() },
            required.span,
        ));
    }

    // A call into another `.cor` module is costed in that module.
    let cost_imports = modules.map(|modules| crate::effects::CostImports::for_root(modules, config));
    for decl in &file.decls {
        let Decl::Agent(agent) = decl else { continue };
        let budget_constraints: Vec<_> = agent
            .constraints
            .iter()
            .filter(|constraint| {
                matches!(
                    crate::effects::canonical_dimension_name(&constraint.dimension.name).as_str(),
                    "cost" | "tokens" | "latency_ms"
                )
            })
            .cloned()
            .collect();
        if budget_constraints.is_empty() {
            continue;
        }

        if let Some(estimate) =
            crate::effects::compute_worst_case_cost_with_types(
                file,
                resolved,
                &registry,
                &agent.name.name,
                &c.types,
                &c.method_calls,
                cost_imports.as_ref(),
            )
        {
            for warning in estimate.warnings.clone() {
                let crate::effects::CostWarningKind::UnboundedLoop { agent, message } =
                    warning.kind;
                c.warnings.push(TypeWarning::new(
                    TypeWarningKind::UnboundedCostAnalysis { agent, message },
                    warning.span,
                ));
            }
            if !estimate.bounded {
                // A budget promises the worst case is at most its limit,
                // which a worst case with no bound cannot be shown to be.
                let reason = estimate
                    .warnings
                    .iter()
                    .map(|warning| {
                        let crate::effects::CostWarningKind::UnboundedLoop { message, .. } = &warning.kind;
                        message.clone()
                    })
                    .next()
                    .unwrap_or_else(|| "a call it makes recurses".to_string());
                c.errors.push(TypeError::with_guarantee(
                    TypeErrorKind::BudgetUnbounded { agent: agent.name.name.clone(), reason },
                    budget_constraints[0].span,
                    "budget.compile_time_ceiling",
                ));
                continue;
            }

            let holds_cost = budget_constraints
                .iter()
                .find(|constraint| crate::effects::canonical_dimension_name(&constraint.dimension.name) == "cost");
            if let Some(constraint) = holds_cost {
                for (prompt, model) in model_prices::unpriced_billed_models(&estimate.tree, file) {
                    c.errors.push(TypeError::new(
                        TypeErrorKind::BudgetModelUnpriced {
                            agent: agent.name.name.clone(),
                            prompt: prompt.name.name.clone(),
                            model: model.name.clone(),
                        },
                        constraint.span,
                    ));
                }
            }

            for constraint in &budget_constraints {
                let dim = crate::effects::canonical_dimension_name(&constraint.dimension.name);
                // Exact (exact money EM-3): `@budget($0.30)` admits three
                // $0.10 calls and refuses a fourth, with no float error.
                let actual = estimate.dimensions.get(&dim).copied().unwrap_or(crate::effects::amount::Decimal::ZERO);
                let Some(limit) = crate::effects::numeric_constraint_value(constraint) else {
                    continue;
                };
                if actual > limit {
                    let path = crate::effects::cost_path_for_dimension(&estimate.tree, &dim);
                    let path_text = if path.is_empty() {
                        "path attribution unavailable".to_string()
                    } else {
                        path.join(" → ")
                    };
                    let message = format!(
                        "{}: {} > {} budget (path: {})",
                        dim,
                        crate::effects::format_numeric_dimension(&dim, actual),
                        crate::effects::format_numeric_dimension(&dim, limit),
                        path_text,
                    );
                    c.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::EffectConstraintViolation {
                            agent: agent.name.name.clone(),
                            dimension: dim,
                            message,
                        },
                        constraint.span,
                        "budget.compile_time_ceiling",
                    ));
                }
            }
        }
    }

    // Confidence on values CV-5: in a file where an agent reaches a call
    // gated on confidence, a model's answer read as a plain value is
    // refused. The value would go on as a sure one, and the gate, on this
    // tier and in a compiled binary alike, would not ask a person.
    if !c.confidence_lost_sites.is_empty() {
        let gate = crate::effects::analyze_effects_with_imports(file, resolved, &registry, root_imports.as_ref(), &c.method_calls)
            .into_iter()
            .find_map(|summary| summary.confidence_gate);
        if let Some(effect) = gate {
            let mut sites: Vec<Span> = c.confidence_lost_sites.iter().copied().collect();
            sites.sort_by_key(|span| (span.start, span.end));
            for span in sites {
                c.errors.push(TypeError::new(TypeErrorKind::ConfidenceLostBeforeGate { effect: effect.clone() }, span));
            }
        }
    }

    // Provenance verification: check that agents returning Grounded<T>
    // actually have a provenance path from a data: grounded source.
    {
        let provenance_violations =
            crate::effects::check_grounded_returns(file, resolved, &registry, &c.grounded_imported_calls);
        for violation in provenance_violations {
            c.errors.push(TypeError::with_guarantee(
                TypeErrorKind::UngroundedReturn {
                    agent: violation.agent_name,
                    message: violation.message,
                },
                violation.span,
                "grounded.provenance_required",
            ));
        }
    }

    c.record_signature_types(file);
    c.check_secret_boundaries(file);
    c.check_secret_answers(file);
    c.check_action_paths(file);
    c.check_actor_sources(file);
    c.check_action_reserved_names(file);
    c.check_action_files(file);
    c.check_response_boundaries(file);
    c.check_ranked_boundaries(file);
    c.check_embedding_columns(file);
    c.check_braces_in_texts(&resolved.braced_texts);

    Checked {
        types: c.types,
        local_types: c.local_types,
        errors: c.errors,
        warnings: c.warnings,
        stream_views: c.stream_views,
        blank_forms: c.blank_forms,
        rule_checks: c.rule_checks,
        calc_rules: c.calc_rules,
        method_calls: c.method_calls,
        imported_calls: c.imported_calls,
        grounded_coercion_sites: c.grounded_coercion_sites,
        confidence_conversion_sites: c.confidence_conversion_sites,
        confidence_dropped_sites: c.confidence_dropped_sites,
        type_refs: c.type_refs,
        secret_type_refs: c.secret_type_refs,
        local_prompts: c.local_prompts,
        test_caller_calls: c.test_caller_calls,
    }
}

struct Checker<'a> {
    file: &'a File,
    /// The resolver's whole output for this file, for the analyses that
    /// read a call's target from it.
    resolved: &'a Resolved,
    symbols: &'a SymbolTable,
    bindings: &'a HashMap<Span, Binding>,
    types: HashMap<Span, Type>,
    errors: Vec<TypeError>,
    warnings: Vec<TypeWarning>,
    /// Whether the declaration being checked is itself `@retired`, so its
    /// calls to other retired declarations are not warned (RD-1): a library
    /// retires a family at once.
    inside_retired: bool,
    stream_views: HashMap<Span, String>,
    blank_forms: HashMap<Span, Type>,
    rule_checks: HashMap<Span, (Type, String)>,
    calc_rules: HashMap<Span, DefId>,
    method_calls: MethodCalls,
    imported_calls: HashMap<Span, ImportedCallTarget>,
    /// Provenance Propagation D5 (slice 7): every value-expression
    /// span where the legacy `Grounded<T> -> T` rule fired during
    /// slot-checking. Populated by `record_if_grounded_coercion` from
    /// the slot-check sites (return / let / yield / call-arg /
    /// struct-field-init / control-flow condition). Surfaces on
    /// `Checked` so IR lowering can insert a visible `UnwrapGrounded`
    /// at each recorded span.
    grounded_coercion_sites: HashSet<Span>,
    /// An operator whose result is not grounded because one operand has
    /// no source: the operator's span, and that operand's.
    unsourced_operands: HashMap<Span, Span>,
    confidence_conversion_sites: HashSet<Span>,
    confidence_dropped_sites: HashSet<Span>,
    /// The dropped sites whose value goes on as a plain one (not a
    /// condition, which consumes it): what CV-5 refuses in a file that
    /// gates a call on confidence.
    confidence_lost_sites: HashSet<Span>,
    /// B06 — the span of the `Decimal` `/` being checked as the
    /// receiver of a `round_<mode>` call, the one place such a division
    /// is accepted. See `checker/decimal.rs`.
    rounded_division: Option<Span>,
    /// What each local and parameter says about how many digits after the
    /// point an amount can have, and each `format_currency` call, judged
    /// once the file is checked. See `checker/amount_places.rs`.
    amounts: amount_places::AmountFacts,
    /// Every root-file type reference resolved so far, by span. See
    /// [`Checked::type_refs`].
    type_refs: HashMap<Span, Type>,
    /// [`Checked::secret_type_refs`], filled by `check_secret_boundaries`.
    secret_type_refs: HashSet<Span>,
    /// [`Checked::local_prompts`].
    local_prompts: Vec<LocalPrompt>,

    /// Indexed declarations for O(1) lookup by DefId. Methods from
    /// `extend` blocks get inserted here too — a method `extend Order: agent
    /// total(o: Order) -> Int` indexes into `agents_by_id` under the
    /// method's allocated DefId, alongside file-level free agents.
    tools_by_id: HashMap<DefId, &'a ToolDecl>,
    /// Connector operations, indexed by DefId (slice 52g-3). An
    /// `operation` is a tool with a declarative body, so a call to one
    /// is typed exactly like a tool call — its signature (params /
    /// effect / effect row / return) lives here.
    operations_by_id: HashMap<DefId, &'a corvid_ast::OperationDecl>,
    prompts_by_id: HashMap<DefId, &'a PromptDecl>,
    agents_by_id: HashMap<DefId, &'a AgentDecl>,
    fns_by_id: HashMap<DefId, &'a corvid_ast::FnDecl>,
    fixtures_by_id: HashMap<DefId, &'a FixtureDecl>,
    types_by_id: HashMap<DefId, &'a TypeDecl>,
    models_by_id: HashMap<DefId, &'a ModelDecl>,

    /// Per-receiver-type method side-table from the
    /// resolver. Method calls (`x.foo(args)`) look up `x`'s declared
    /// type then this map to find the method's `DefId`, after which
    /// dispatch reuses the existing tool / prompt / agent call paths.
    methods: &'a HashMap<DefId, HashMap<String, MethodEntry>>,
    /// Sum-type side-table (45h): variant DefId -> (owner, index).
    variant_owners: &'a HashMap<DefId, (DefId, u32)>,
    /// The variants this file has through sum types it imports with `use`.
    imported_variants: &'a HashMap<DefId, corvid_resolve::ImportedVariantOwner>,

    /// Replay-pattern side-table from the resolver. Gives the
    /// `DefId` (for prompt/tool resolutions) or the `Approve`
    /// marker for approval-label patterns, keyed by the pattern's
    /// own span. The checker uses it to compute capture types
    /// without re-resolving string literals.
    replay_pattern_bindings: &'a HashMap<Span, ReplayPatternBinding>,

    /// Cross-file module resolution populated by
    /// `corvid_driver::build_module_resolution`. When `None`, the
    /// checker falls back to single-file semantics and any
    /// `TypeRef::Qualified` yields an `ImportsNotLoaded` error. When `Some`, qualified references to unknown aliases /
    /// private members / unknown members surface typed errors, and
    /// successful public type exports resolve to `Type::ImportedStruct`.
    module_resolution: Option<&'a corvid_resolve::ModuleResolution>,

    /// The effect registry, built before the main check pass so
    /// `check_*_call` can apply the Provenance Propagation Design X
    /// rule (D1 part A): a call to a prompt / tool / agent whose
    /// effect row carries `data: grounded` has its return type
    /// wrapped to `Grounded<T>`.
    registry: &'a crate::effects::EffectRegistry,
    /// Each imported module's own effect registry, by the module's path
    /// (`module_effect_registry`). What an imported declaration's effect
    /// row is read against.
    module_registries: Option<&'a HashMap<std::path::PathBuf, crate::effects::EffectRegistry>>,
    /// The callee position of each call into another module whose result
    /// is `Grounded<T>`, for the pass that proves a source on every return
    /// path (`check_grounded_returns`), which cannot read a module itself.
    grounded_imported_calls: HashSet<Span>,
    /// This file's imports, for following a call into a module: what a
    /// branch chosen by untrusted data reaches through one.
    root_imports: Option<&'a crate::effects::CostImports<'a>>,
    /// The MCP servers `corvid.toml` declares, when there is one: which of
    /// them ask a person to approve each call, so such a call counts as an
    /// approval step of the entry point that reaches it.
    mcp: Option<&'a crate::config::McpConfig>,
    /// The `corvid.toml` the configuration was read from, to name in a
    /// message about what it does not declare.
    config_file: Option<&'a std::path::Path>,

    /// The model files the program imports, opened (B51).
    models: Option<&'a crate::model_table::ModelTable>,

    /// Type of each local binding, populated as we enter scopes.
    local_types: HashMap<LocalId, Type>,
    written_locals: HashSet<LocalId>,
    /// Other names for one place, for a stream two arms read.
    same_places: shared_stream::SamePlaces,
    browser_models: HashMap<LocalId, Option<Type>>,
    browser_field_types: HashMap<Span, Type>,

    /// Declared return type of the currently-checked function-like.
    current_return: Option<Type>,
    /// Whether the body being checked is a route's that answers `html`,
    /// the one place `return status 422 <page>` may refuse a request.
    answers_page: bool,
    in_agent_body: bool,
    /// The agent being checked is `@wrapping`: its `Int` arithmetic wraps,
    /// so constant arithmetic that would overflow is not a fault.
    wrapping_arithmetic: bool,
    /// Nesting depth of `for`/`while` loops around the statement
    /// being checked — `break`/`continue` require depth > 0
    /// (slice 45k).
    loop_depth: usize,
    /// The blocks around the code being checked and the names match
    /// patterns bind, which keep one type inside a branch or a loop
    /// (`checker/branch_bindings.rs`).
    branch: branch_bindings::BranchBindings,
    /// The names that hold a value on every path to the line being
    /// checked (`checker/value_before_read.rs`).
    value_flow: value_before_read::ValueFlow,
    /// The condition, when the code being checked runs only because of
    /// what an untrusted value said (tainted methods TM-1): inside a
    /// branch a `Tainted<Bool>` chose, or after one that can leave its
    /// block. A call that needs approval is refused there.
    untrusted_branch: Option<Span>,
    /// Whether the pattern being checked takes an untrusted value apart
    /// (tainted methods TM-3): each name it binds is untrusted.
    pattern_untrusted: bool,
    /// Whether the pattern being checked takes an `Uncertain<T>` apart,
    /// so every name it binds is uncertain too (confidence on values
    /// CV-2).
    pattern_uncertain: bool,
    /// Alias-expansion depth guard (slice 45n): `type A = B` chains
    /// expand through `named_type_to_type`; a cycle would recurse
    /// forever without this.
    alias_depth: usize,
    in_test_body: bool,
    /// While a `test`'s body and assertions are checked: whether it has a
    /// `caller:` line. `None` everywhere else.
    test_has_caller: Option<bool>,
    /// [`Checked::test_caller_calls`].
    test_caller_calls: HashSet<Span>,
    saw_stream_output: bool,
    /// Whether the lambda being checked calls a function value that has
    /// effects (`lambda_check.rs`). Set by `check_function_value_call`.
    calls_value_with_effects: bool,
    /// The agents of this file that do nothing outside themselves: no
    /// call of a tool, prompt or agent that does something, no question
    /// to a person, no database. A lambda that calls one does nothing by
    /// that call (`function_effects.rs`). Empty on the first check; filled
    /// for a second only when the first refused a function value.
    quiet_agents: std::cell::RefCell<HashSet<DefId>>,
    /// Whether the purity walk is deciding a lambda (or an agent for
    /// `quiet_agents`), where a call of a quiet agent does nothing, and
    /// not a `calc`, which calls no agent at all.
    walking_for_lambda: std::cell::Cell<bool>,
    /// For a lambda bound to a name without its parameters' types, the
    /// types the calls of that name in the same body give them
    /// (`lambda_check.rs`), by the lambda's span.
    bound_lambda_params: HashMap<Span, Vec<Option<Type>>>,

    /// Approvals visible at the current point. Represented as a flat
    /// stack that is truncated back to its parent's length when a block
    /// is exited. This gives block-local effect scoping for free.
    approvals: Vec<Approval>,

    /// Every approve token seen anywhere in the current agent's body,
    /// including ones currently out of lexical scope. Used by the
    /// dangerous-call check to discriminate between two registry
    /// rows: `approval.dangerous_call_requires_token` (no approve at
    /// all) vs `approval.token_lexical_only` (an approve with the
    /// right label+arity exists somewhere in this agent but is out
    /// of lexical scope at the call site). Reset at every agent
    /// boundary via `check_agent`'s prev-swap pattern.
    approvals_seen_in_agent: Vec<Approval>,
    /// The call whose values are being checked, where one given too few has
    /// no value to underline ([`Self::place_of_a_wrong_count`]).
    call_being_checked: Span,

    /// Monotonic per-effect epochs used to prove `Weak::upgrade(...)`
    /// stays ahead of invalidating effects.
    effect_frontier: EffectFrontier,

    /// Last-refresh snapshot per weak local.
    weak_refresh: HashMap<LocalId, EffectFrontier>,

    /// Whether the file declares any `identity` block (slice 51h). A
    /// route `requires` policy is only legal when it does.
    has_identity: bool,

    /// Role names declared in the identity block's `roles:` (slice 52f).
    /// A `requires role("...")` clause must reference one of these.
    identity_roles: std::collections::HashSet<String>,

    /// The union of all permissions declared across the identity block's
    /// roles (slice 52f). A `requires permission("...")` clause must
    /// reference one of these.
    identity_permissions: std::collections::HashSet<String>,

    /// The roles whose own permissions include `approvals.decide`. The
    /// role an `@approval(role: ...)` names must be one of these: a
    /// reviewer needs that role and that permission, so a role without
    /// it leaves a request nobody holding only that role can decide.
    roles_that_decide_approvals: std::collections::HashSet<String>,
}

#[derive(Debug, Clone)]
struct Approval {
    /// The user-written label (e.g. `IssueRefund`).
    label: String,
    /// Number of arguments in the approve.
    arity: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct EffectFrontier {
    tool_call: u64,
    llm: u64,
    approve: u64,
    human: u64,
}

impl EffectFrontier {
    fn bumped(mut self, effect: WeakEffect) -> Self {
        match effect {
            WeakEffect::ToolCall => self.tool_call += 1,
            WeakEffect::Llm => self.llm += 1,
            WeakEffect::Approve => self.approve += 1,
            WeakEffect::Human => self.human += 1,
        }
        self
    }

    fn merge_max(self, other: Self) -> Self {
        Self {
            tool_call: self.tool_call.max(other.tool_call),
            llm: self.llm.max(other.llm),
            approve: self.approve.max(other.approve),
            human: self.human.max(other.human),
        }
    }

    fn meet_min(self, other: Self) -> Self {
        Self {
            tool_call: self.tool_call.min(other.tool_call),
            llm: self.llm.min(other.llm),
            approve: self.approve.min(other.approve),
            human: self.human.min(other.human),
        }
    }

    fn invalidating_effects_since(
        &self,
        refreshed_at: &EffectFrontier,
        row: WeakEffectRow,
    ) -> Vec<String> {
        let mut effects = Vec::new();
        if row.tool_call && self.tool_call != refreshed_at.tool_call {
            effects.push("tool_call".into());
        }
        if row.llm && self.llm != refreshed_at.llm {
            effects.push("llm".into());
        }
        if row.approve && self.approve != refreshed_at.approve {
            effects.push("approve".into());
        }
        if row.human && self.human != refreshed_at.human {
            effects.push("human".into());
        }
        effects
    }
}

/// [`Checker::type_name`] for code that holds only the declarations, such
/// as a helper that also borrows the checker's errors.
pub(super) fn type_name_in(types: &HashMap<DefId, &TypeDecl>, ty: &Type) -> String {
    ty.display_name_with(&|id| types.get(&id).map(|decl| decl.name.name.clone()))
}

impl<'a> Checker<'a> {
    /// A type's name for a message, with each declared record and sum
    /// named as the program declares it (`List<Note>`, never
    /// `List<struct>`). Every checker message names types through this.
    pub(super) fn type_name(&self, ty: &Type) -> String {
        type_name_in(&self.types_by_id, ty)
    }

    /// A model's `provider:` names a provider Corvid calls, and comes with
    /// the provider's own id for the model as `name:`, so a call to the
    /// model reaches that provider (embeddings E1). A model with neither is
    /// served by whatever adapter answers to its name, as before.
    fn check_model_provider(&mut self, m: &corvid_ast::ModelDecl) {
        let field = |name: &str| m.fields.iter().find(|f| f.name.name == name);
        let invalid = |field: &corvid_ast::ModelField, message: String| {
            TypeError::new(
                TypeErrorKind::ModelFieldInvalid { model: m.name.name.clone(), field: field.name.name.clone(), message },
                field.span,
            )
        };
        let provider = field("provider");
        let name = field("name");
        if let Some(provider) = provider {
            match &provider.value {
                corvid_ast::DimensionValue::Name(value) if crate::MODEL_PROVIDERS.contains(&value.as_str()) => {}
                _ => self.errors.push(invalid(
                    provider,
                    format!("a model's provider is one of {}", crate::MODEL_PROVIDERS.map(|p| format!("`{p}`")).join(", ")),
                )),
            }
        }
        if let Some(name) = name {
            if !matches!(&name.value, corvid_ast::DimensionValue::Name(value) if !value.is_empty()) {
                self.errors.push(invalid(name, "a model's `name:` is the provider's id for it, such as `\"gpt-4o-mini\"`".to_string()));
            }
        }
        if let Some(effects) = field("effects") {
            let declared = matches!(&effects.value, corvid_ast::DimensionValue::Name(effect)
                if self.file.decls.iter().any(|decl| matches!(decl, corvid_ast::Decl::Effect(e) if &e.name.name == effect)));
            if !declared {
                self.errors.push(invalid(effects, "a model's `effects:` names an effect the program declares".to_string()));
            }
        }
        match (provider, name) {
            (Some(provider), None) => self.errors.push(invalid(
                provider,
                "`provider:` needs `name:`, the provider's id for the model, such as `name: \"gpt-4o-mini\"`".to_string(),
            )),
            (None, Some(name)) => self.errors.push(invalid(
                name,
                format!("`name:` needs `provider:`, the provider that serves it: one of {}", crate::MODEL_PROVIDERS.join(", ")),
            )),
            _ => {}
        }
    }
}

impl<'a> Checker<'a> {
    /// Labels must be readable. JSON keys must be nonempty and unique.
    /// Keys come from `corvid_ast::json_key`, the rule lowering and the
    /// contract use, so what is checked here is what is sent.
    fn check_field_names(&mut self, t: &corvid_ast::TypeDecl) {
        let mut seen: HashMap<String, &str> = HashMap::new();
        for field in &t.fields {
            if field.label.as_deref().is_some_and(|label| label.trim().is_empty()) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::InvalidForm {
                        message: format!("write a label for `{}` in the quotes or leave out `shown as`", field.name.name),
                    },
                    field.span,
                ));
            }
            let key = corvid_ast::json_key(&field.name.name, field.json_key.as_deref(), t.json_case);
            let message = if key.is_empty() {
                Some(format!("field `{}` has an empty JSON key", field.name.name))
            } else {
                seen.insert(key.clone(), &field.name.name).map(|other| {
                    format!(
                        "fields `{other}` and `{}` both have the JSON key `{key}`",
                        field.name.name
                    )
                })
            };
            if let Some(message) = message {
                self.errors.push(TypeError::new(
                    TypeErrorKind::JsonKeyInvalid { type_name: t.name.name.clone(), message },
                    field.span,
                ));
            }
        }
    }

    /// Each parameter refinement fits its parameter's type, by the rule
    /// a field's does.
    fn check_param_refinements(&mut self, callable: &str, params: &[corvid_ast::Param]) {
        for param in params {
            let Some(refinement) = &param.refinement else { continue };
            let (type_name, optional) = self.refined_type_name(&param.ty);
            let problem = match refinement.calc() {
                Some(rule) => self.calc_rule_problem(rule, &param.ty, "parameter"),
                None => refinement_problem(refinement, &type_name, optional, "parameter"),
            };
            if let Some(message) = problem {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ParamRefinementInvalid {
                        callable: callable.to_string(),
                        param: param.name.name.clone(),
                        message,
                    },
                    param.span,
                ));
            }
        }
    }

    /// The name of the type a refinement is held to: the type written,
    /// or the one it stands for when it is an alias, however many
    /// aliases deep and whichever file declares them. An alias is its
    /// target everywhere, so `Cents where between(0, 100)` is a
    /// refinement of an `Int` when `type Cents = Int`.
    ///
    /// A rule on an `Option<T>` is said of the `T` it holds, when it holds
    /// one, as `Type::ruled` says for every check that runs: the name is
    /// then `T`'s, and `true` says an `Option` was opened. One `Option` is
    /// opened, never two.
    fn refined_type_name(&self, ty: &corvid_ast::TypeRef) -> (String, bool) {
        let mut ty = ty;
        let mut opened = false;
        // An alias cycle is reported at its declaration.
        for _ in 0..32 {
            if let corvid_ast::TypeRef::Generic { name, args, .. } = ty {
                if let ("Option", [inner], false) = (name.name.as_str(), args.as_slice(), opened) {
                    opened = true;
                    ty = inner;
                    continue;
                }
            }
            let name = match ty {
                corvid_ast::TypeRef::Named { name, .. } | corvid_ast::TypeRef::Generic { name, .. } => &name.name,
                _ => return (String::new(), opened),
            };
            let declared_here = self.symbols.lookup_def(name).and_then(|id| self.types_by_id.get(&id).copied());
            let declared = declared_here.or_else(|| {
                let modules = self.module_resolution?;
                let target = modules.lookup_imported_use(name)?;
                let module = modules.lookup_by_path(&target.module_path)?;
                module.file.decls.iter().find_map(|decl| match decl {
                    Decl::Type(decl) if decl.name.name == target.export.name => Some(decl),
                    _ => None,
                })
            });
            match declared.and_then(|decl| decl.alias.as_ref()) {
                Some(target) => ty = target,
                None => return (name.clone(), opened),
            }
        }
        (String::new(), opened)
    }

    /// Why the calc `rule` names cannot refine a slot of type `slot`, if
    /// it cannot (calc refinements). A rule is a calc of this module that
    /// takes the one value it judges, of the slot's type, and returns
    /// `Bool`. A rule that fits is recorded for lowering by where its
    /// name is written.
    fn calc_rule_problem(&mut self, rule: &corvid_ast::CalcRule, slot: &corvid_ast::TypeRef, what: &str) -> Option<String> {
        let name = &rule.name;
        // Narrowed for now, by name: a parameter's rule is run where the
        // call starts, which the next slice builds. A field's is run here.
        if what == "parameter" {
            return Some(format!("a parameter cannot be refined by a calc yet; `where {name}` works on a record's field, and a parameter takes a range, `where between(1, 50)`, a length, `where len_between(1, 80)`, or `where not_blank`"));
        }
        let calc = self.file.decls.iter().find_map(|decl| match decl {
            Decl::Fn(calc) if calc.name.name == *name => Some(calc),
            _ => None,
        });
        let Some(calc) = calc else {
            let declared = self.symbols.lookup_def(name).is_some();
            return Some(if declared {
                format!("`{name}` is not a calc; only a calc can be a rule, because a rule must only compute, the same way every time")
            } else if self.module_resolution.is_some_and(|modules| modules.lookup_imported_use(name).is_some()) {
                format!("`{name}` is imported from another module, and a rule must be a calc declared in this module for now; declare a calc here that calls it")
            } else {
                format!("there is no calc `{name}`; a {what} is refined by a range, `where between(1, 50)`, or by a calc that takes the value and returns `Bool`")
            });
        };
        let [param] = calc.params.as_slice() else {
            return Some(format!("`{name}` takes {} parameters; a rule takes the one value it judges", calc.params.len()));
        };
        let (takes, given) = (self.type_ref_to_type(&param.ty), self.type_ref_to_type(slot));
        // A calc rule is given the whole value of its slot, an `Option`
        // included, so the calc says what `None` means: it may refuse it,
        // which a built-in rule never does. A calc that takes the `T` an
        // `Option<T>` holds is refused by name, with the fix.
        if matches!(&given, Type::Option(inner) if **inner == takes) {
            return Some(format!(
                "`{name}` takes a `{}`, and the {what} is an `{}`: a calc rule is given the whole value, so make `{name}` take an `{}` and say what `None` means",
                self.type_name(&takes),
                self.type_name(&given),
                self.type_name(&given)
            ));
        }
        if takes != given {
            return Some(format!("`{name}` takes a `{}`, and the {what} is a `{}`", self.type_name(&takes), self.type_name(&given)));
        }
        let returns = self.type_ref_to_type(&calc.return_ty);
        if returns != Type::Bool {
            return Some(format!("`{name}` returns `{}`; a rule returns `Bool`", self.type_name(&returns)));
        }
        if let Some(id) = self.symbols.lookup_def(name) {
            self.calc_rules.insert(rule.span, id);
        }
        None
    }

    /// Each refinement of `t` fits its field's type. `calc_rule_refused`
    /// is asked about a field whose rule is a calc, for a declaration
    /// that cannot hold one yet (a table's column): its answer is the
    /// refusal, and `None` lets the rule be checked as a record's is.
    fn check_field_refinements(
        &mut self,
        t: &corvid_ast::TypeDecl,
        calc_rule_refused: impl Fn(&corvid_ast::Field, &corvid_ast::CalcRule) -> Option<String>,
    ) {
        // A variant's payload fields take refinements as record fields do.
        for field in t.fields.iter().chain(t.variants.iter().flat_map(|v| v.fields.iter())) {
            let Some(refinement) = &field.refinement else {
                continue;
            };
            let (field_type_name, optional) = self.refined_type_name(&field.ty);
            let message = match refinement.calc() {
                Some(rule) => calc_rule_refused(field, rule).or_else(|| self.calc_rule_problem(rule, &field.ty, "field")),
                None => refinement_problem(refinement, &field_type_name, optional, "field"),
            };
            if let Some(message) = message {
                self.errors.push(TypeError::new(
                    TypeErrorKind::RefinementInvalid {
                        type_name: t.name.name.clone(),
                        field: field.name.name.clone(),
                        message,
                    },
                    field.span,
                ));
            }
        }
    }

    fn new(
        file: &'a File,
        resolved: &'a Resolved,
        module_resolution: Option<&'a corvid_resolve::ModuleResolution>,
        registry: &'a crate::effects::EffectRegistry,
    ) -> Self {
        let mut tools = HashMap::new();
        let mut operations = HashMap::new();
        let mut prompts = HashMap::new();
        let mut agents = HashMap::new();
        let mut fns = HashMap::new();
        let mut fixtures = HashMap::new();
        let mut types = HashMap::new();
        let mut models = HashMap::new();

        for decl in &file.decls {
            match decl {
                Decl::Tool(t) => {
                    if let Some(id) = resolved.symbols.lookup_def(&t.name.name) {
                        tools.insert(id, t);
                    }
                }
                Decl::Prompt(p) => {
                    if let Some(id) = resolved.symbols.lookup_def(&p.name.name) {
                        prompts.insert(id, p);
                    }
                }
                Decl::Agent(a) => {
                    if let Some(id) = resolved.symbols.lookup_def(&a.name.name) {
                        agents.insert(id, a);
                    }
                }
                Decl::Fn(f) => {
                    if let Some(id) = resolved.symbols.lookup_def(&f.name.name) {
                        fns.insert(id, f);
                    }
                }
                Decl::Fixture(f) => {
                    if let Some(id) = resolved.symbols.lookup_def(&f.name.name) {
                        fixtures.insert(id, f);
                    }
                }
                Decl::Eval(_) | Decl::Test(_) | Decl::Mock(_) | Decl::Schedule(_) => {}
                Decl::Type(t) => {
                    if let Some(id) = resolved.symbols.lookup_def(&t.name.name) {
                        types.insert(id, t);
                    }
                }
                Decl::Table(t) => {
                    if let Some(id) = resolved.symbols.lookup_def(&t.record.name.name) {
                        types.insert(id, &t.record);
                    }
                }
                Decl::Database(_) => {}
                Decl::Traces(_) => {}
                Decl::Store(_) => {}
                Decl::Import(_) => {}
                Decl::Effect(_) => {}
                Decl::Model(m) => {
                    if let Some(id) = resolved.symbols.lookup_def(&m.name.name) {
                        models.insert(id, m);
                    }
                }
                Decl::Server(_) => {}
                Decl::Identity(_) => {}
                Decl::Connector(c) => {
                    // 52g-3: each operation is a callable tool; index its
                    // signature by DefId so a call to it types identically
                    // to a tool call.
                    for op in &c.operations {
                        if let Some(id) = resolved.symbols.lookup_def(&op.name.name) {
                            operations.insert(id, op);
                        }
                    }
                }
                Decl::Extend(ext) => {
                    // Index method decls by their allocated DefIds
                    // (from the resolver's
                    // method side-table) into the same per-kind
                    // tables free decls use, so call-resolution can
                    // dispatch uniformly.
                    let Some(type_def_id) = resolved.symbols.lookup_def(&ext.type_name.name) else {
                        continue;
                    };
                    let Some(method_table) = resolved.methods.get(&type_def_id) else {
                        continue;
                    };
                    for method in &ext.methods {
                        let name = method.name().name.as_str();
                        let Some(entry) = method_table.get(name) else {
                            continue;
                        };
                        match &method.kind {
                            ExtendMethodKind::Tool(t) => {
                                tools.insert(entry.def_id, t);
                            }
                            ExtendMethodKind::Prompt(p) => {
                                prompts.insert(entry.def_id, p);
                            }
                            ExtendMethodKind::Agent(a) => {
                                agents.insert(entry.def_id, a);
                            }
                        }
                    }
                }
            }
        }

        Self {
            resolved,
            symbols: &resolved.symbols,
            bindings: &resolved.bindings,
            types: HashMap::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            inside_retired: false,
            stream_views: HashMap::new(),
            blank_forms: HashMap::new(),
            rule_checks: HashMap::new(),
            calc_rules: HashMap::new(),
            method_calls: MethodCalls::new(),
            imported_calls: HashMap::new(),
            grounded_coercion_sites: HashSet::new(),
            unsourced_operands: HashMap::new(),
            confidence_conversion_sites: HashSet::new(),
            confidence_dropped_sites: HashSet::new(),
            confidence_lost_sites: HashSet::new(),
            rounded_division: None,
            amounts: Default::default(),
            type_refs: HashMap::new(),
            secret_type_refs: HashSet::new(),
            local_prompts: Vec::new(),
            tools_by_id: tools,
            file,
            operations_by_id: operations,
            prompts_by_id: prompts,
            agents_by_id: agents,
            fns_by_id: fns,
            fixtures_by_id: fixtures,
            types_by_id: types,
            models_by_id: models,
            methods: &resolved.methods,
            variant_owners: &resolved.variant_owners,
            imported_variants: &resolved.imported_variants,
            replay_pattern_bindings: &resolved.replay_pattern_bindings,
            module_resolution,
            registry,
            models: None,
            local_types: HashMap::new(),
            written_locals: HashSet::new(),
            same_places: Default::default(),
            browser_models: HashMap::new(),
            browser_field_types: HashMap::new(),
            current_return: None,
            answers_page: false,
            in_agent_body: false,
            wrapping_arithmetic: false,
            loop_depth: 0,
            branch: Default::default(),
            value_flow: Default::default(),
            untrusted_branch: None,
            pattern_untrusted: false,
            module_registries: None,
            grounded_imported_calls: HashSet::new(),
            root_imports: None,
            mcp: None,
            config_file: None,
            pattern_uncertain: false,
            alias_depth: 0,
            in_test_body: false,
            test_has_caller: None,
            test_caller_calls: HashSet::new(),
            saw_stream_output: false,
            calls_value_with_effects: false,
            quiet_agents: std::cell::RefCell::new(HashSet::new()),
            walking_for_lambda: std::cell::Cell::new(false),
            bound_lambda_params: HashMap::new(),
            approvals: Vec::new(),
            approvals_seen_in_agent: Vec::new(),
            call_being_checked: Span::new(0, 0),
            effect_frontier: EffectFrontier::default(),
            weak_refresh: HashMap::new(),
            has_identity: file
                .decls
                .iter()
                .any(|d| matches!(d, Decl::Identity(_))),
            identity_roles: file
                .decls
                .iter()
                .filter_map(|d| match d {
                    Decl::Identity(id) => Some(id),
                    _ => None,
                })
                .flat_map(|id| id.roles.iter().map(|r| r.name.clone()))
                .collect(),
            identity_permissions: file
                .decls
                .iter()
                .filter_map(|d| match d {
                    Decl::Identity(id) => Some(id),
                    _ => None,
                })
                .flat_map(|id| id.roles.iter().flat_map(|r| r.permissions.iter().cloned()))
                .collect(),
            roles_that_decide_approvals: file
                .decls
                .iter()
                .filter_map(|d| match d {
                    Decl::Identity(id) => Some(id),
                    _ => None,
                })
                .flat_map(|id| id.roles.iter())
                .filter(|role| role.permissions.iter().any(|permission| permission == "approvals.decide"))
                .map(|role| role.name.clone())
                .collect(),
        }
    }

    // ------------------------------------------------------------
    // File-level traversal.
    // ------------------------------------------------------------

    /// A type the file declares or imports under a built-in's name: a core
    /// scalar's name is refused, and any other built-in it hides is named
    /// in a warning (see [`Type::builtin_named`]).
    fn check_builtin_type_names(&mut self, file: &File) {
        let mut names: Vec<(&corvid_ast::Ident, bool)> = Vec::new();
        for decl in &file.decls {
            match decl {
                Decl::Type(ty) => names.push((&ty.name, true)),
                Decl::Table(table) => names.push((table.name(), true)),
                Decl::Import(import) => {
                    for item in &import.use_items {
                        names.push((item.alias.as_ref().unwrap_or(&item.name), false));
                    }
                }
                _ => {}
            }
        }
        for (ident, declared_here) in names {
            let name = ident.name.as_str();
            if Type::compiler_known(name).is_none() {
                continue;
            }
            if Type::is_reserved_name(name) {
                self.errors.push(TypeError::new(TypeErrorKind::ReservedTypeName { name: name.to_string() }, ident.span));
                continue;
            }
            // An imported `use` hides the built-in only when it is a type.
            let hides = declared_here || self.named_type_to_type(name, ident.span) != Type::compiler_known(name).unwrap_or(Type::Unknown);
            if hides {
                self.warnings.push(TypeWarning::new(TypeWarningKind::BuiltinTypeHidden { name: name.to_string() }, ident.span));
            }
        }
    }

    /// Warn about each parameter of an agent or a calc that its body never
    /// reads (readiness 191), when the program itself calls it: then every
    /// call is the author's to change. Not checked: what is called from
    /// outside with a signature it does not choose, such as an action, a
    /// page's event handler, an approver or `main`; a prompt, a tool or a
    /// mock; an agent exported to C; and a name starting with `_`.
    fn check_unused_parameters(&mut self, file: &File) {
        let mut functions: Vec<(&str, &[corvid_ast::Param])> = Vec::new();
        for decl in &file.decls {
            match decl {
                Decl::Agent(a) if a.extern_abi.is_none() => functions.push((&a.name.name, &a.params)),
                Decl::Fn(f) => functions.push((&f.name.name, &f.params)),
                _ => {}
            }
        }
        // The declarations the program calls: a name that refers to one
        // anywhere but its own declaration.
        let called: HashSet<corvid_resolve::DefId> = self
            .bindings
            .values()
            .filter_map(|binding| match binding {
                Binding::Decl(id) => Some(*id),
                _ => None,
            })
            .collect();
        functions.retain(|(name, _)| self.symbols.lookup_def(name).is_some_and(|id| called.contains(&id)));
        let declared: HashSet<Span> = functions.iter().flat_map(|(_, params)| params.iter().map(|param| param.name.span)).collect();
        // Every local something other than a parameter's own name refers to.
        let read: HashSet<corvid_resolve::LocalId> = self
            .bindings
            .iter()
            .filter(|(span, _)| !declared.contains(span))
            .filter_map(|(_, binding)| match binding {
                Binding::Local(id) => Some(*id),
                _ => None,
            })
            .collect();
        for (function, params) in functions {
            for param in params {
                if param.name.name.starts_with('_') {
                    continue;
                }
                if let Some(Binding::Local(id)) = self.bindings.get(&param.name.span) {
                    if !read.contains(id) {
                        self.warnings.push(TypeWarning::new(
                            TypeWarningKind::UnusedParameter { function: function.to_string(), parameter: param.name.name.clone() },
                            param.name.span,
                        ));
                    }
                }
            }
        }
    }

    fn check_file(&mut self, file: &File) {
        self.check_builtin_type_names(file);
        self.check_unused_parameters(file);
        for decl in &file.decls {
            match decl {
                Decl::Agent(a) => self.check_param_refinements(&a.name.name, &a.params),
                Decl::Fn(f) => self.check_param_refinements(&f.name.name, &f.params),
                Decl::Prompt(p) => self.check_param_refinements(&p.name.name, &p.params),
                Decl::Tool(t) => self.check_param_refinements(&t.name.name, &t.params),
                Decl::Extend(ext) => {
                    for method in &ext.methods {
                        match &method.kind {
                            ExtendMethodKind::Agent(a) => self.check_param_refinements(&a.name.name, &a.params),
                            ExtendMethodKind::Prompt(p) => self.check_param_refinements(&p.name.name, &p.params),
                            ExtendMethodKind::Tool(t) => self.check_param_refinements(&t.name.name, &t.params),
                        }
                    }
                }
                _ => {}
            }
        }
        self.check_action_request_limits(&file.decls);
        for decl in &file.decls {
            match decl {
                Decl::Agent(a) => {
                    self.inside_retired = a.retired.is_some();
                    self.check_agent(a);
                    self.inside_retired = false;
                }
                Decl::Fn(f) => self.check_fn(f),
                Decl::Eval(e) => self.check_eval(e),
                Decl::Test(t) => self.check_test(t),
                Decl::Fixture(f) => self.check_fixture(f),
                Decl::Mock(m) => self.check_mock(m),
                Decl::Prompt(p) => self.check_prompt(p),
                Decl::Server(s) => self.check_server(s),
                // Model sampling fields (slice 46a): validate
                // ranges at the declaration so a typo'd
                // `temperature: 20` fails compile, not dispatch.
                Decl::Model(m) => {
                    self.check_model_provider(m);
                    // A model that draws says at what size, as width by
                    // height: the provider is never left to pick one.
                    if m.fields.iter().any(|f| f.name.name == "draws") {
                        let size = m.fields.iter().find(|f| f.name.name == "size");
                        let well_formed = size.is_some_and(|f| match &f.value {
                            corvid_ast::DimensionValue::Name(size) => size
                                .split_once('x')
                                .is_some_and(|(w, h)| [w, h].iter().all(|n| n.parse::<u32>().is_ok_and(|n| n > 0))),
                            _ => false,
                        });
                        if !well_formed {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::ModelFieldInvalid {
                                    model: m.name.name.clone(),
                                    field: "size".into(),
                                    message: "a model that `draws:` names its size as width by height, such as `size: \"1024x1024\"`; the provider never picks one".into(),
                                },
                                size.map_or(m.span, |f| f.span),
                            ));
                        }
                    }
                    // A model that draws says at what quality: the provider's
                    // setting decides what each drawing costs, so it is
                    // declared, never left to the provider's default.
                    if m.fields.iter().any(|f| f.name.name == "draws")
                        && !m.fields.iter().any(|f| f.name.name == "quality" && matches!(f.value, corvid_ast::DimensionValue::Name(_)))
                    {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::ModelFieldInvalid {
                                model: m.name.name.clone(),
                                field: "quality".into(),
                                message: "a model that `draws:` names the provider's quality, such as `quality: low`: it sets what each drawing costs, so it is never left to the provider's default".into(),
                            },
                            m.span,
                        ));
                    }
                    // A model that speaks says in whose voice: the provider
                    // is never left to pick one.
                    if m.fields.iter().any(|f| f.name.name == "speaks") && !m.fields.iter().any(|f| f.name.name == "voice") {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::ModelFieldInvalid {
                                model: m.name.name.clone(),
                                field: "voice".into(),
                                message: "a model that `speaks:` names its voice, such as `voice: \"alloy\"`; the provider never picks one".into(),
                            },
                            m.span,
                        ));
                    }
                    self.check_model_prices(m);
                    for f in &m.fields {
                        // `transcribes:` says whether the model turns audio
                        // into a transcript (AI breadth B1), so only `true`
                        // or `false` says it.
                        if f.name.name == "transcribes" && !matches!(f.value, corvid_ast::DimensionValue::Bool(_)) {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::ModelFieldInvalid {
                                    model: m.name.name.clone(),
                                    field: f.name.name.clone(),
                                    message: "it is `true` or `false`".to_string(),
                                },
                                f.span,
                            ));
                            continue;
                        }
                        // `speaks:` and `draws:` name the format the model
                        // gives (AI breadth B2, B3), one the contract accepts
                        // as an upload of its kind.
                        if f.name.name == "speaks" || f.name.name == "draws" {
                            let (lookup, all): (fn(&str) -> Option<corvid_ast::MediaFormat>, &[corvid_ast::MediaFormat]) = if f.name.name == "speaks" {
                                (corvid_ast::speech_format, &corvid_ast::SPEECH_FORMATS)
                            } else {
                                (corvid_ast::image_format, &corvid_ast::IMAGE_FORMATS)
                            };
                            let named = match &f.value {
                                corvid_ast::DimensionValue::Name(format) => lookup(format).is_some(),
                                _ => false,
                            };
                            if !named {
                                let formats: Vec<&str> = all.iter().map(|format| format.name).collect();
                                self.errors.push(TypeError::new(
                                    TypeErrorKind::ModelFieldInvalid {
                                        model: m.name.name.clone(),
                                        field: f.name.name.clone(),
                                        message: format!("it names the {} format the model gives: {}", if f.name.name == "speaks" { "audio" } else { "image" }, formats.join(", ")),
                                    },
                                    f.span,
                                ));
                            }
                            continue;
                        }
                        let corvid_ast::DimensionValue::Number(n) = &f.value else {
                            continue;
                        };
                        let bad = match f.name.name.as_str() {
                            "temperature" => !(0.0..=2.0).contains(n),
                            "top_p" => !(0.0..=1.0).contains(n),
                            "max_tokens" => *n < 1.0 || n.fract() != 0.0,
                            "embeds" => *n < 1.0 || n.fract() != 0.0 || *n > u32::MAX as f64,
                            _ => false,
                        };
                        if bad {
                            self.errors.push(TypeError::new(
                                TypeErrorKind::ModelFieldInvalid {
                                    model: m.name.name.clone(),
                                    field: f.name.name.clone(),
                                    message: format!("value {n} is out of range"),
                                },
                                f.span,
                            ));
                        }
                    }
                }
                Decl::Type(t) => {
                    self.check_field_refinements(t, |_, _| None);
                    self.check_field_names(t);
                    self.check_variant_statuses(t);
                }
                Decl::Table(t) => {
                    self.check_table(t);
                    self.check_field_names(&t.record);
                }
                Decl::Database(d) => self.check_database(d),
                // Checked for the whole file below, as one declaration.
                Decl::Traces(_) => {}
                Decl::Identity(i) => self.check_identity(i),
                Decl::Connector(c) => self.check_connector(c),
                Decl::Tool(t) => self.check_retired_json_decoder_tool(t),
                Decl::Store(_)
                | Decl::Import(_)
                | Decl::Effect(_)
                | Decl::Schedule(_) => {}
                Decl::Extend(ext) => {
                    // Typecheck agent method bodies the same way free
                    // agents are checked.
                    // Tool methods have no body. Prompt methods
                    // have a template (not a code block) — its
                    // typecheck is the same as a free prompt's.
                    for method in &ext.methods {
                        match &method.kind {
                            ExtendMethodKind::Agent(a) => self.check_agent(a),
                            ExtendMethodKind::Prompt(p) => self.check_prompt(p),
                            ExtendMethodKind::Tool(_) => {}
                        }
                    }
                }
            }
        }
        self.check_traces(file);
        self.check_schedule_policies(file);
        self.check_schedule_targets(file);
        self.check_amounts_fit_their_currency();
    }

    /// The effect registry a declaration's effect row is read against:
    /// its own module's for an imported declaration, this file's
    /// otherwise.
    pub(super) fn registry_of(
        &self,
        declared_in: Option<&corvid_resolve::ResolvedModule>,
    ) -> &'a crate::effects::EffectRegistry {
        declared_in
            .and_then(|module| self.module_registries.and_then(|registries| registries.get(&module.path)))
            .unwrap_or(self.registry)
    }

    /// The type a signature's type reference stands for, resolved in the
    /// module that declares it.
    pub(super) fn signature_type(
        &mut self,
        tr: &corvid_ast::TypeRef,
        declared_in: Option<&corvid_resolve::ResolvedModule>,
    ) -> Type {
        match declared_in {
            Some(module) => self.imported_type_ref_to_type(tr, module),
            None => self.type_ref_to_type(tr),
        }
    }

    /// Whether the program asks for the approval `label`: an `approve`
    /// line names it, in this file or in a file it imports, or it is the
    /// label of a dangerous tool declared here. An `approve` needs no
    /// dangerous tool behind it, so the lines themselves are read, from
    /// the resolver's list of them.
    fn has_known_approval_label(&self, label: &str) -> bool {
        self.resolved.approval_labels.contains(label)
            || self.module_resolution.is_some_and(|modules| {
                modules.all_modules.values().any(|module| module.resolved.approval_labels.contains(label))
            })
            || self.tools_by_id.values().any(|tool| {
                matches!(tool.effect, Effect::Dangerous) && pascal_case(&tool.name.name) == label
            })
            || self.operations_by_id.values().any(|op| matches!(op.effect, Effect::Dangerous) && pascal_case(&op.name.name) == label)
    }

    /// Provenance Propagation D5 (slice 7): record `span` if `from`
    /// is a `Grounded<...>` type being silently coerced into a
    /// non-grounded `to` slot. Call at every slot-check site that
    /// invokes `is_assignable_to` (return, with a status or without / let / yield / call-arg /
    /// struct-field-init), plus control-flow conditions that strip
    /// grounded via `.ungrounded()`. The recorded spans drive IR
    /// lowering to emit visible `UnwrapGrounded` nodes; missing a
    /// site is a silent moat hole, so the enumeration is the
    /// load-bearing property here, not the helper's wording.
    ///
    /// The same sites are where a confidence is dropped or a plain value
    /// becomes an uncertain one, so the one enumeration records both.
    pub(super) fn record_if_grounded_coercion(&mut self, from: &Type, to: &Type, span: Span) {
        if matches!(from, Type::Grounded(_)) && !matches!(to, Type::Grounded(_)) {
            self.grounded_coercion_sites.insert(span);
        }
        let uncertain = |ty: &Type| ty.mentions(&|part| matches!(part, Type::Uncertain(_)));
        if (uncertain(from) || uncertain(to)) && from != to && !matches!(from, Type::Unknown) && !matches!(to, Type::Unknown) {
            self.confidence_conversion_sites.insert(span);
        }
        if from.is_uncertain() && !to.is_uncertain() && !matches!(to, Type::Unknown) {
            self.confidence_dropped_sites.insert(span);
            self.confidence_lost_sites.insert(span);
        }
    }

    /// A condition consumes its `Bool`: an `if`, a `while`, `and`/`or` and
    /// a `match` guard. A confidence ends there, and nothing goes on from
    /// it as a plain value, so it is not a confidence lost before a gate.
    pub(super) fn record_condition(&mut self, from: &Type, span: Span) {
        self.record_if_grounded_coercion(from, &Type::Bool, span);
        self.confidence_lost_sites.remove(&span);
    }

    /// The arguments of a tool or a prompt call are read with their
    /// confidence: a tool's gate, and a prompt's own answer, take it from
    /// them. The callee's parameter is plain, and the value is not
    /// converted first.
    pub(super) fn callee_reads_confidence(&mut self, args: &[corvid_ast::Expr]) {
        for arg in args {
            self.confidence_dropped_sites.remove(&arg.span());
            self.confidence_lost_sites.remove(&arg.span());
        }
    }

    fn bind_params(&mut self, params: &[Param]) {
        for p in params {
            if let Some(Binding::Local(local_id)) = self.bindings.get(&p.name.span) {
                let ty = self.type_ref_to_type(&p.ty);
                self.note_amount_param(*local_id, p, &ty);
                if matches!(ty, Type::Weak(_, _)) {
                    self.weak_refresh.insert(*local_id, self.effect_frontier);
                } else {
                    self.weak_refresh.remove(local_id);
                }
                self.local_types.insert(*local_id, ty);
            }
        }
    }

    // ------------------------------------------------------------
    // Blocks and statements.
    // ------------------------------------------------------------

    // ------------------------------------------------------------
    // Expressions.
    // ------------------------------------------------------------
}

mod actions;
mod approval_steps;
mod body_answers;
mod branch_bindings;
mod runtime_approvals;
mod mcp_servers_declared;
mod call;
mod test_caller;
mod media_routes;
mod refusal_return;
mod retired;
mod model_call;
mod model_decl_call;
mod model_prices;
mod case;
mod decl;
mod declared_type;
mod decl_eval;
mod traces;
mod schedule_policy;
mod schedule_target;
mod decl_extern_c;
mod decimal;
mod amount_places;
pub(crate) use amount_places::digits_in_words;
mod constant_int;
mod constant_float;
mod bytes;
mod crypto_arguments;
mod secrets;
mod secret_answers;
mod embedding_columns;
mod ranked_boundaries;
mod response_boundaries;
mod currency;
mod page_language;
mod braces_in_texts;
mod request_timeout;
pub use request_timeout::MAX_REQUEST_TIMEOUT_SECS;
pub(crate) mod variant_status;
mod time;
mod form;
mod live;
mod decl_grounded_pure;
mod decl_replayability;
mod effect_decl;
mod lambda_check;
mod function_effects;
mod fn_check;
mod struct_literal_check;
mod match_check;
mod match_coverage;
mod sum_variants;
mod expr;
mod fan_out;
mod shared_stream;
pub use fan_out::FAN_OUT_MAX_LIMIT;
mod import_call;
mod imported_methods;
pub use imported_methods::record_imported_method_calls;
mod stream_view;
mod shown_rows;
mod json_methods;
mod rule_check;
mod regex_methods;
mod request_text;
mod signature_types;
mod tables;
mod value_before_read;
mod written_locals;
mod ops;
mod prompt;
mod stmt;
mod stream;
mod types;

pub use case::{approve_label_for, approver_agent_for_label};
pub(crate) use case::{pascal_case, snake_case};

fn is_weakable_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::String | Type::Struct(_) | Type::ImportedStruct(_) | Type::List(_)
    )
}

/// Why `refinement` cannot refine a `type_name` slot, if it cannot: the
/// one rule fields and parameters share. `what` names the slot. When
/// `optional`, the slot is an `Option` of `type_name`, which the rule is
/// said of when it holds a value, and the message names the `Option`.
fn refinement_problem(refinement: &corvid_ast::Refinement, type_name: &str, optional: bool, what: &str) -> Option<String> {
    let shown = if optional { format!("Option<{type_name}>") } else { type_name.to_string() };
    match *refinement {
        // A range holds a number: an `Int`, or a `Decimal`, where whole
        // bounds are decimals too (`Refinement::on_a_decimal`).
        corvid_ast::Refinement::Between { .. } if type_name != "Int" && type_name != "Decimal" => Some(format!(
            "refinement `{}` requires an Int {what} or a Decimal one, but the {what} is `{shown}`",
            refinement.describe()
        )),
        // A bound with a decimal point is no bound for an `Int`: say so,
        // and never round it to one.
        corvid_ast::Refinement::DecimalBetween { .. } if type_name == "Int" => Some(format!(
            "refinement `{}` has a decimal bound, and the {what} is an `{shown}`: write whole bounds, or make the {what} a `Decimal`",
            refinement.describe()
        )),
        corvid_ast::Refinement::DecimalBetween { .. } if type_name != "Decimal" => Some(format!(
            "refinement `{}` requires a Decimal {what}, but the {what} is `{shown}`",
            refinement.describe()
        )),
        corvid_ast::Refinement::DecimalBetween { min, max, .. } if min > max => {
            Some(format!("refinement `{}` has min > max", refinement.describe()))
        }
        // Decimal places are a `Decimal`'s: an `Int` has none, and no
        // other type is written with a point and digits.
        corvid_ast::Refinement::AtMostPlaces { .. } if type_name == "Int" => Some(format!(
            "refinement `{}` counts decimal places, and the {what} is an `{shown}`, which has none: remove `at_most_places`, or make the {what} a `Decimal`",
            refinement.describe()
        )),
        corvid_ast::Refinement::AtMostPlaces { .. } if type_name != "Decimal" => Some(format!(
            "refinement `{}` requires a Decimal {what}, but the {what} is `{shown}`",
            refinement.describe()
        )),
        corvid_ast::Refinement::AtMostPlaces { range: Some(range), .. } if range.min > range.max => {
            Some(format!("refinement `{}` has min > max", refinement.describe()))
        }
        corvid_ast::Refinement::LenBetween { .. } if type_name != "String" && type_name != "List" => Some(format!(
            "refinement `{}` requires a String or List {what}, but the {what} is `{shown}`",
            refinement.describe()
        )),
        // Blank is said of text. A list has no white space to be made of.
        corvid_ast::Refinement::NotBlank { .. } if type_name != "String" => Some(format!(
            "refinement `{}` requires a String {what}, but the {what} is `{shown}`",
            refinement.describe()
        )),
        corvid_ast::Refinement::NotBlank { length: Some((min, max)), .. } if min > max => {
            Some(format!("refinement `{}` has min > max", refinement.describe()))
        }
        corvid_ast::Refinement::Between { min, max, .. } if min > max => {
            Some(format!("refinement `{}` has min > max", refinement.describe()))
        }
        corvid_ast::Refinement::LenBetween { min, max, .. } if min > max => {
            Some(format!("refinement `{}` has min > max", refinement.describe()))
        }
        _ => None,
    }
}

/// The effect registry a program's checks compose costs with: its own
/// effect declarations, and the public effects of the modules it imports.
/// Local declarations win on a name collision. The checker's `@budget`
/// analysis and `corvid graph` both use it, so they agree on every cost.
/// The effect registry of an imported `module`: its own effects, private
/// ones included, and the public effects of the modules it imports. The
/// one rule for "what does this module's effect row mean", read by the
/// checker for a call into the module, by effect analysis and by costing.
pub fn module_effect_registry(
    module: &corvid_resolve::ResolvedModule,
    all_modules: &HashMap<std::path::PathBuf, corvid_resolve::ResolvedModule>,
    config: Option<&crate::config::CorvidConfig>,
) -> crate::effects::EffectRegistry {
    let find = |path: &std::path::PathBuf| {
        all_modules.get(path).or_else(|| all_modules.values().find(|module| &module.path == path))
    };
    let imported: Vec<&corvid_resolve::ResolvedModule> = module
        .imports
        .aliases
        .values()
        .chain(module.imports.uses.values().map(|used| &used.module_path))
        .filter_map(find)
        .collect();
    effect_registry_from(&module.file, imported, config)
}

pub fn effect_registry_for(
    file: &File,
    modules: Option<&corvid_resolve::ModuleResolution>,
    config: Option<&crate::config::CorvidConfig>,
) -> crate::effects::EffectRegistry {
    let imported: Vec<&corvid_resolve::ResolvedModule> =
        modules.map(|modules| modules.root_imports.values().collect()).unwrap_or_default();
    effect_registry_from(file, imported, config)
}

/// The effect registry of `file`, which imports the modules `imported`:
/// their public effects, then its own. The root file's registry and each
/// imported module's (for costing a call into it) are built by this rule.
pub fn effect_registry_from(
    file: &File,
    imported: Vec<&corvid_resolve::ResolvedModule>,
    config: Option<&crate::config::CorvidConfig>,
) -> crate::effects::EffectRegistry {
    // Slice 45o: imported PUBLIC effects join the registry so
    // `import "./std/json" use json_egress_read` + `uses
    // json_egress_read` composes exactly like a locally-declared
    // effect. Local declarations win on name collisions (they are
    // pushed after, and `from_decls` is last-wins), matching the
    // shadowing story everywhere else.
    let mut decls: Vec<corvid_ast::EffectDecl> = Vec::new();
    for module in imported {
        for decl in &module.file.decls {
            if let Decl::Effect(e) = decl {
                if !matches!(e.visibility, corvid_ast::Visibility::Private) {
                    decls.push(e.clone());
                }
            }
        }
    }
    decls.extend(file.decls.iter().filter_map(|d| match d {
        Decl::Effect(e) => Some(e.clone()),
        _ => None,
    }));
    crate::effects::EffectRegistry::from_decls_with_config(&decls, config)
}
