//! Lower a typed AST into IR.
//!
//! Every AST construct maps to an IR construct. References are resolved
//! via the resolver's side-table; types come from the checker's side-table.

mod stream;

use crate::imports::{build_imported_def_ids, ImportedDefKey};
use crate::types::*;
use corvid_ast::{
    AgentAttribute, AgentDecl, BinaryOp, Block, ConnectorAuth, ConnectorDecl, Decl, Effect,
    EvalAssert, EvalDecl, Expr, ExtendMethodKind, ExternAbi, File, FixtureDecl, HttpRouteDecl,
    Ident, ImportDecl, ImportSource, Literal, MockDecl, OperationDecl, Param, PromptDecl, ReplayArm,
    ReplayPattern, ServerDecl, Span, Stmt, TestDecl, ToolArgPattern, ToolDecl, TypeDecl, TypeRef,
    UnaryOp,
};
use corvid_resolve::{
    resolver::MethodEntry, Binding, BuiltIn, DeclKind, DefId, LocalId, ModuleResolution, Resolved,
    ResolvedModule, SymbolTable,
};
use corvid_types::effects::{canonical_dimension_name, numeric_constraint_value, EffectRegistry};
use corvid_types::{Checked, ImportedCallKind, ImportedCallTarget, Type};
use std::collections::HashMap;
use std::path::PathBuf;

/// The names calls to imported Python functions go by, for each one whose
/// name is not the usual `python:<module>.<function>`. The driver gives
/// them to declarations that would otherwise share a name and not be the
/// same call; a call and an `approve` of it both take the name from here.
pub type PythonCallNames = HashMap<DefId, String>;

/// Entry point: produce an `IrFile` from parsed/resolved/checked sources.
pub fn lower(file: &File, resolved: &Resolved, checked: &Checked) -> IrFile {
    lower_naming_python_calls(file, resolved, checked, None, None, &PythonCallNames::new())
}

/// [`lower`], given the file's text, so each declaration and lambda
/// carries its [`crate::source_hash`]: what names it in a durable job.
pub fn lower_from_source(file: &File, resolved: &Resolved, checked: &Checked, source: &str) -> IrFile {
    lower_naming_python_calls(file, resolved, checked, None, Some(source), &PythonCallNames::new())
}

/// Lower with cross-file module metadata. This is the file-backed
/// counterpart to [`lower`]: a type another file declares is lowered
/// as the declaration it names in the one merged table of types, as
/// `Type::Struct`, whichever file names it.
pub fn lower_with_modules(
    file: &File,
    resolved: &Resolved,
    checked: &Checked,
    modules: &ModuleResolution,
    checked_modules: &HashMap<PathBuf, Checked>,
    root_source: Option<&str>,
) -> IrFile {
    lower_naming_python_calls(file, resolved, checked, Some((modules, checked_modules)), root_source, &PythonCallNames::new())
}

/// [`lower_from_source`], or [`lower_with_modules`] when given modules,
/// with the calls to imported Python functions in `names` going by the
/// names it gives them.
pub fn lower_naming_python_calls(
    file: &File,
    resolved: &Resolved,
    checked: &Checked,
    modules: Option<(&ModuleResolution, &HashMap<PathBuf, Checked>)>,
    root_source: Option<&str>,
    names: &PythonCallNames,
) -> IrFile {
    let Some((modules, checked_modules)) = modules else {
        let imported_def_ids = HashMap::new();
        let mut l = Lowerer::new(file, resolved, checked, None, None, &imported_def_ids, names);
        l.source = root_source;
        return l.lower_file(file);
    };
    let imported_def_ids = build_imported_def_ids(resolved, modules);
    let mut l = Lowerer::new(file, resolved, checked, Some(modules), None, &imported_def_ids, names);
    l.source = root_source;
    let mut ir = l.lower_file(file);

    let mut loaded = modules.all_modules.values().collect::<Vec<_>>();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    // The root file's own declarations, so a module's declaration of the
    // same name is known to be ambiguous.
    let root_declarations: std::collections::HashSet<String> =
        ir.types.iter().map(|t| t.name.clone()).chain(ir.tools.iter().map(|t| t.name.clone())).chain(ir.prompts.iter().map(|p| p.name.clone())).collect();
    for module in loaded {
        let Some(module_checked) = checked_modules.get(&module.path) else {
            continue;
        };
        let mut module_lowerer = Lowerer::new(
            module.file.as_ref(),
            module.resolved.as_ref(),
            module_checked,
            Some(modules),
            Some(module),
            &imported_def_ids,
            names,
        )
        .numbering_forms_after(ir.forms.len());
        let module_ir = module_lowerer.lower_file(module.file.as_ref());
        ir.forms.extend(module_ir.forms);
        let declared = module_ir.types.iter().map(|t| &t.name).chain(module_ir.tools.iter().map(|t| &t.name)).chain(module_ir.prompts.iter().map(|p| &p.name));
        for name in declared {
            let source = if root_declarations.contains(name) || ir.declaration_sources.contains_key(name) { None } else { Some(module.path.clone()) };
            ir.declaration_sources.insert(name.clone(), source);
        }
        ir.types.extend(module_ir.types);
        ir.tools.extend(module_ir.tools);
        ir.prompts.extend(module_ir.prompts);
        // A module's agents keep spans in the module's own file, so a run
        // error inside one is shown there (first-hour audit, stumble 16).
        for agent in &module_ir.agents {
            // By id, which no two agents share, so a job of this agent is
            // never taken for one of the same name in another file.
            ir.agent_modules.insert(agent.id, module.path.clone());
        }
        ir.agents.extend(module_ir.agents);
        // A module's connectors travel with the operations its agents call,
        // so every consumer of `connectors` (the interpreter's dispatch, the
        // runtime's real-mode specs, the startup checks, the native gate and
        // the specs a built program embeds) sees them as it sees the root
        // file's. Each operation's `tool_id` is already remapped into the
        // program's ids, as the module's tools are. A connector or
        // operation name is one name across the program (E0345, refused
        // when checked), so nothing here can shadow another file's.
        ir.connectors.extend(module_ir.connectors);
        // A module's model imports travel with its agents, each marked with
        // the module that declares it, so its calls find their own file.
        ir.imports.extend(module_ir.imports.into_iter().filter(|import| import.source == IrImportSource::Model));
        // So do its declared models, so the runtime knows each one its
        // agents call. A model is one name across the program: the driver
        // refuses two different declarations under one name (E0339), so a
        // name already here is the same declaration, kept once.
        for model in module_ir.models {
            if !ir.models.iter().any(|known| known.name == model.name) {
                ir.models.push(model);
            }
        }
    }

    ir
}

/// The conflict case a built-in names, for `Changed`, `Deleted` and
/// `Taken` (B09). A case is a sum-type variant of the reserved
/// [`corvid_types::CONFLICT_TYPE_ID`] at run time.
fn conflict_case(builtin: BuiltIn) -> Option<corvid_types::ConflictCase> {
    Some(match builtin {
        BuiltIn::Changed => corvid_types::ConflictCase::Changed,
        BuiltIn::Deleted => corvid_types::ConflictCase::Deleted,
        BuiltIn::Taken => corvid_types::ConflictCase::Taken,
        _ => return None,
    })
}

/// The pattern for one conflict case.
fn conflict_pattern(case: corvid_types::ConflictCase, args: Vec<IrPattern>) -> IrPattern {
    IrPattern::Variant {
        owner: corvid_types::CONFLICT_TYPE_ID,
        variant_index: case.index(),
        variant_name: case.name().to_string(),
        args,
    }
}

/// Building one conflict case.
fn conflict_constructor(case: corvid_types::ConflictCase, args: Vec<IrExpr>) -> IrExprKind {
    IrExprKind::Call {
        kind: IrCallKind::EnumConstructor { def_id: corvid_types::CONFLICT_TYPE_ID, variant_index: case.index() },
        callee_name: case.name().to_string(),
        args,
    }
}

/// The route a `form_for` call posts to, which the checker holds to a
/// literal such as `"POST /books"`.
fn route_form_target(target: &Expr) -> Option<crate::IrFormTarget> {
    match target {
        Expr::Literal { value: corvid_ast::Literal::String(route), .. } => Some(crate::IrFormTarget::Route(route.clone())),
        _ => None,
    }
}

/// The revision of a table row that has never been stored (B09).
fn zero_revision(span: Span) -> IrExpr {
    IrExpr { kind: IrExprKind::Literal(IrLiteral::Int(0)), ty: Type::Int, span }
}

/// High base for synthetic per-route handler-agent `DefId`s (slice
/// 52a). Real declarations use small sequential ids, so this never
/// collides; synthetic agents are invoked only by name.
const SYNTHETIC_ROUTE_AGENT_DEF_ID_BASE: u32 = 0x4000_0000;

/// The stable name of the synthetic handler agent for a route (slice
/// 52a): `__route__<METHOD>__<mangled-path>`. Deterministic so the
/// route and its handler agent agree without threading extra state.
/// The stable name of the synthetic agent that computes a `live`
/// declaration's snapshot (B14): `__live__<mangled-path>`.
pub fn synthetic_live_agent_name(path: &str) -> String {
    let mangled: String = path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("__live__{mangled}")
}

/// Whether `name` is an agent the compiler made for a route or a `live`
/// declaration, by the two names above. No program can declare one: a
/// name a person writes does not start with two underscores and a word
/// the compiler keeps.
pub fn is_synthetic_agent_name(name: &str) -> bool {
    name.starts_with("__route__") || name.starts_with("__live__")
}

impl IrFile {
    /// The agents a person wrote in the program's own file, in order: not
    /// those of an imported module (`std:ui` alone has about two hundred),
    /// not the ones the compiler makes for a route or a `live`
    /// declaration, and not a `calc` or an `action`: both are kept in
    /// `agents` so every engine runs them one way, and neither is an agent
    /// to the person who wrote it. The names a message offers when it
    /// lists a program's agents, for `corvid run` and for a native build
    /// alike.
    pub fn own_agent_names(&self) -> Vec<String> {
        self.own_agents().map(|agent| agent.name.clone()).collect()
    }

    /// The agents [`own_agent_names`](Self::own_agent_names) names.
    pub fn own_agents(&self) -> impl Iterator<Item = &IrAgent> {
        self.agents
            .iter()
            .filter(|agent| !self.agent_modules.contains_key(&agent.id) && !is_synthetic_agent_name(&agent.name))
            .filter(|agent| !agent.pure_fn && !self.actions.iter().any(|action| action.agent == agent.id))
    }
}

pub fn synthetic_route_agent_name(method: corvid_ast::HttpMethod, path: &str) -> String {
    let mangled: String = path
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("__route__{}__{}", method.as_str(), mangled)
}

/// The synthetic struct type of the `actor` bound in an authenticated
/// route body (slice 52a): the checker's own definition, so the two
/// layers cannot disagree about it.
fn actor_route_params_type() -> Type {
    Type::actor()
}

struct Lowerer<'a> {
    /// The file being lowered, for declarations expressions refer to.
    file: &'a File,
    python_members: HashMap<(DefId, String), (DefId, String)>,
    python_call_names: &'a PythonCallNames,
    symbols: &'a SymbolTable,
    bindings: &'a HashMap<Span, Binding>,
    /// Expression types as lowering reads them: the checker's, with every
    /// `Uncertain<T>` read as its `T`. Confidence has no run-time form of
    /// its own until CV-3, so both tiers run an uncertain value as its
    /// value; this and the declared types (`remap_struct_type_deep`) are
    /// the two places that say so.
    types: std::borrow::Cow<'a, HashMap<Span, Type>>,
    /// The checker's own expression types, `Uncertain` kept. Read only to
    /// resolve a builtin method, since `value.confidence()` exists on the
    /// wrapper and not on the value inside it.
    checked_types: &'a HashMap<Span, Type>,
    /// Where an `Uncertain<T>` is read as its plain `T`
    /// (`Checked.confidence_dropped_sites`): the confidence ends there.
    /// Each is wrapped in `UnwrapGrounded` around a value whose IR type is
    /// plain, which the interpreter runs by dropping a confidence that has
    /// no source and native code runs as the value it already is.
    confidence_dropped_sites: &'a std::collections::HashSet<Span>,
    /// Set while resolving a declared type whose JSON form carries a
    /// confidence: a record or variant field, a route's response.
    keep_uncertain: std::cell::Cell<bool>,
    /// Per-receiver-type method side-table from the
    /// resolver. `lower_file` walks `Decl::Extend` blocks and looks
    /// up each method's allocated DefId here so the IR emits methods
    /// alongside free decls in the per-kind vectors.
    methods: &'a HashMap<DefId, HashMap<String, MethodEntry>>,
    variant_owners: &'a HashMap<DefId, (DefId, u32)>,
    /// The variants this file has through sum types it imports with `use`.
    imported_variants: &'a HashMap<DefId, corvid_resolve::ImportedVariantOwner>,
    /// Effect name → confidence gate threshold, populated from
    /// `EffectDecl`s with `trust: autonomous_if_confident(T)` dimension.
    /// Used during tool lowering to set `IrTool.confidence_gate`.
    confidence_gates: HashMap<String, f64>,
    effect_registry: EffectRegistry,
    module_resolution: Option<&'a ModuleResolution>,
    current_module: Option<&'a ResolvedModule>,
    /// The text of the file being lowered, from which each declaration's
    /// and lambda's [`crate::source_hash`] is taken. A module's own source;
    /// the root file's when the caller gives it.
    source: Option<&'a str>,
    imported_def_ids: &'a HashMap<ImportedDefKey, DefId>,
    stream_views: &'a HashMap<Span, String>,
    blank_forms: &'a HashMap<Span, Type>,
    /// [`Checked::rule_checks`]: the field each `Type.field.check(value)`
    /// asks.
    rule_checks: &'a HashMap<Span, (Type, String)>,
    calc_rules: &'a HashMap<Span, DefId>,
    /// [`Checked::test_caller_calls`]: the calls tests with a `caller:`
    /// line make to actions directly.
    test_caller_calls: &'a std::collections::HashSet<Span>,
    imported_calls: &'a HashMap<Span, ImportedCallTarget>,
    /// Provenance Propagation D5 (slice 7b): every value-expression
    /// span the typechecker flagged (`Checked.grounded_coercion_sites`)
    /// as the site of a silent `Grounded<T> -> T` strip. `lower_expr`
    /// wraps the produced `IrExpr` in `IrExprKind::UnwrapGrounded` at
    /// each match, so `@grounded_pure` (slice 9) can fail a function
    /// whose body launders a grounded value through any slot-check.
    grounded_coercion_sites: &'a std::collections::HashSet<Span>,
    /// The checker's resolved type for every type reference
    /// (`Checked.type_refs`). Lowering never resolves a type reference
    /// itself; it reads this table and remaps ids across modules.
    type_refs: &'a HashMap<Span, Type>,
    wrapping_arithmetic: bool,
    /// Route-local side-table (slice 52a): per-route `path`/`query`/
    /// `body`/`actor` `LocalId`s, so `lower_server` can build a
    /// synthetic handler agent the runtime executes.
    route_locals: &'a HashMap<Span, corvid_resolve::RouteLocals>,
    /// Monotonic `DefId` allocator for synthetic per-route handler
    /// agents (slice 52a). Starts at a high base so it never collides
    /// with a real declaration's id; these agents are only ever
    /// invoked by name, so the id just needs to be unique in the
    /// runtime's `agents_by_id` map.
    next_synthetic_def_id: u32,
    /// The number of each `form_for` call lowered here, and the list of
    /// them the compiled program keeps.
    form_numbers: crate::form_numbers::FormNumbers,
}

impl<'a> Lowerer<'a> {
    /// The action of this module an expression names, for `form_for` and
    /// `button_for` (B10-2b-5).
    /// A field's or parameter's refinement as the program runs it, on a
    /// slot of type `ty`: a calc rule carries the definition the checker
    /// resolved its name to, and a range on a `Decimal` is a range of
    /// decimals however its bounds were written, so nothing that runs the
    /// program meets an `Int`'s range on a `Decimal`.
    fn lowered_refinement(&self, refinement: &Option<corvid_ast::Refinement>, ty: &Type) -> Option<corvid_ast::Refinement> {
        match refinement {
            Some(corvid_ast::Refinement::Calc(rule)) => Some(corvid_ast::Refinement::Calc(corvid_ast::CalcRule {
                def_id: self.calc_rules.get(&rule.span).map(|id| self.remap_def_id(*id).0),
                ..rule.clone()
            })),
            // On an `Option<Decimal>` too: the rule is said of the value it
            // holds (`Type::ruled`).
            Some(range) if matches!(ty.bare().ruled().bare(), Type::Decimal) => Some(range.on_a_decimal()),
            other => other.clone(),
        }
    }

    fn action_named(&self, expr: &Expr) -> Option<&'a AgentDecl> {
        let Expr::Ident { name, .. } = expr else { return None };
        self.file.decls.iter().find_map(|decl| match decl {
            Decl::Agent(agent) if agent.action.is_some() && agent.name.name == name.name => Some(agent),
            _ => None,
        })
    }

    /// The name of an action's one input parameter, when its input is a
    /// single value rather than a whole input record; through the same
    /// rule the contract and `corvid serve` use.
    fn single_input_name(&self, agent: &AgentDecl) -> Option<String> {
        let inputs: Vec<(&str, &Type)> = agent
            .params
            .iter()
            .filter_map(|param| Some((param.name.name.as_str(), self.type_refs.get(&param.ty.span())?)))
            .filter(|(_, ty)| !corvid_types::action_input::is_caller(ty))
            .collect();
        if corvid_types::action_input::whole_input_type(inputs.iter().map(|(_, ty)| *ty)).is_some() {
            return None;
        }
        match inputs.as_slice() {
            [(name, _)] => Some((*name).to_string()),
            _ => None,
        }
    }

    fn new(
        file: &'a File,
        resolved: &'a Resolved,
        checked: &'a Checked,
        module_resolution: Option<&'a ModuleResolution>,
        current_module: Option<&'a ResolvedModule>,
        imported_def_ids: &'a HashMap<ImportedDefKey, DefId>,
        python_call_names: &'a PythonCallNames,
    ) -> Self {
        Self {
            file,
            python_members: HashMap::new(),
            python_call_names,
            symbols: &resolved.symbols,
            bindings: &resolved.bindings,
            types: types_without_uncertain(&checked.types),
            checked_types: &checked.types,
            confidence_dropped_sites: &checked.confidence_dropped_sites,
            keep_uncertain: std::cell::Cell::new(false),
            methods: &resolved.methods,
            variant_owners: &resolved.variant_owners,
            imported_variants: &resolved.imported_variants,
            confidence_gates: HashMap::new(),
            effect_registry: EffectRegistry::default(),
            module_resolution,
            current_module,
            source: current_module.map(|module| module.source.as_str()),
            imported_def_ids,
            stream_views: &checked.stream_views,
            blank_forms: &checked.blank_forms,
            rule_checks: &checked.rule_checks,
            calc_rules: &checked.calc_rules,
            test_caller_calls: &checked.test_caller_calls,
            imported_calls: &checked.imported_calls,
            grounded_coercion_sites: &checked.grounded_coercion_sites,
            type_refs: &checked.type_refs,
            wrapping_arithmetic: false,
            route_locals: &resolved.route_locals,
            next_synthetic_def_id: SYNTHETIC_ROUTE_AGENT_DEF_ID_BASE,
            form_numbers: crate::form_numbers::FormNumbers::after(0),
        }
    }

    /// The same lowering, numbering its forms after the `before` forms
    /// the files lowered ahead of this one hold.
    fn numbering_forms_after(mut self, before: usize) -> Self {
        self.form_numbers = crate::form_numbers::FormNumbers::after(before);
        self
    }

    fn remap_def_id(&self, def_id: DefId) -> DefId {
        let Some(module) = self.current_module else {
            return def_id;
        };
        self.imported_def_ids
            .get(&ImportedDefKey {
                module_path: module.path.to_string_lossy().into_owned(),
                def_id,
            })
            .copied()
            .unwrap_or(def_id)
    }

    fn remap_imported_target(&self, target: &ImportedCallTarget) -> DefId {
        self.imported_def_ids
            .get(&ImportedDefKey {
                module_path: target.module_path.clone(),
                def_id: target.def_id,
            })
            .copied()
            .unwrap_or(target.def_id)
    }

    /// Align a struct *type*'s `DefId` with the merged `ir.types` layout
    /// table (which, with imported-struct *construction*, is keyed by the
    /// cross-module-remapped id from `build_imported_def_ids`).
    ///
    /// Two cases:
    /// - `Type::Struct(id)` — a module agent's local struct carries the
    ///   module's own `DefId` in `checked.types`; `remap_def_id` maps it
    ///   to the appended (remapped) id. For the root file this is a no-op
    ///   (`current_module == None`), so root-file local structs are
    ///   unchanged.
    /// - `Type::ImportedStruct` — the root-file resolvers emit the
    ///   original per-module id; translated via `imported_def_ids`, it is
    ///   a `Type::Struct` like any other.
    ///
    /// Consumers that read the struct *name* are unaffected.
    fn remap_struct_type(&self, ty: Type) -> Type {
        match ty {
            Type::Struct(id) => Type::Struct(self.remap_def_id(id)),
            Type::ImportedStruct(imported) => {
                let Some(remapped) = self.imported_def_ids.get(&ImportedDefKey {
                    module_path: imported.module_path.clone(),
                    def_id: imported.def_id,
                }) else {
                    return Type::ImportedStruct(imported);
                };
                // A type from another file is simply a declaration in the
                // merged IR type table, in the root file as in a module.
                // The root file kept `ImportedStruct` once, and each reader
                // of the program that named only `Struct` was silently
                // wrong about it: an imported error's `@status` was not
                // answered, and a live page over an imported choice failed.
                Type::Struct(*remapped)
            }
            other => other,
        }
    }

    /// [`Self::remap_struct_type`] applied to every record id inside a
    /// declared type: a signature, an annotation, a field.
    fn remap_struct_type_deep(&self, ty: Type) -> Type {
        self.remap_records_inside(ty, self.keep_uncertain.get())
    }

    /// [`Self::remap_struct_type`] applied to every record id inside the
    /// type of a value, which keeps `Uncertain` wherever the checker put
    /// it. A record inside a list, an option, a map or a result must key
    /// the merged `ir.types` table as a record on its own does: native
    /// code compares a list's element with what is appended to it, and
    /// lays the element out from that table.
    fn remap_value_type(&self, ty: Type) -> Type {
        self.remap_records_inside(ty, true)
    }

    fn remap_records_inside(&self, ty: Type, keep_uncertain: bool) -> Type {
        let deep = |inner: Box<Type>| Box::new(self.remap_records_inside(*inner, keep_uncertain));
        match ty {
            Type::Option(inner) => Type::Option(deep(inner)),
            Type::List(inner) => Type::List(deep(inner)),
            Type::Stream(inner) => Type::Stream(deep(inner)),
            Type::Tainted(inner) => Type::Tainted(deep(inner)),
            // A record field and a route's response keep the wrapper,
            // so the JSON encoder writes its form (CV-6a); every other
            // declared type runs as its value until CV-4.
            Type::Uncertain(inner) if keep_uncertain => Type::Uncertain(deep(inner)),
            Type::Uncertain(inner) => self.remap_records_inside(*inner, keep_uncertain),
            Type::Grounded(inner) => Type::Grounded(deep(inner)),
            Type::Partial(inner) => Type::Partial(deep(inner)),
            Type::ResumeToken(inner) => Type::ResumeToken(deep(inner)),
            Type::Upload(inner) => Type::Upload(deep(inner)),
            Type::Page(inner) => Type::Page(deep(inner)),
            Type::Ranked(inner) => Type::Ranked(deep(inner)),
            Type::Response(inner) => Type::Response(deep(inner)),
            Type::Conflict(row, cases) => Type::Conflict(deep(row), cases),
            Type::Weak(inner, effects) => Type::Weak(deep(inner), effects),
            Type::Map(key, item) => Type::Map(deep(key), deep(item)),
            Type::Result(ok, err) => Type::Result(deep(ok), deep(err)),
            Type::Function { params, ret, effect, has_effects } => Type::Function {
                params: params.into_iter().map(|p| self.remap_records_inside(p, keep_uncertain)).collect(),
                ret: deep(ret),
                effect,
                has_effects,
            },
            Type::RouteParams(fields) => Type::RouteParams(
                fields.into_iter().map(|(name, ty)| (name, self.remap_records_inside(ty, keep_uncertain))).collect(),
            ),
            other => self.remap_struct_type(other),
        }
    }

    /// Scan the file's effect declarations for `trust: autonomous_if_confident(T)`
    /// dimension values and populate the confidence_gates table.
    fn populate_confidence_gates(&mut self, file: &File) {
        for decl in &file.decls {
            let Decl::Effect(effect) = decl else { continue };
            for dim in &effect.dimensions {
                if dim.name.name == "trust" {
                    if let corvid_ast::DimensionValue::ConfidenceGated { threshold, .. } =
                        &dim.value
                    {
                        self.confidence_gates
                            .insert(effect.name.name.clone(), *threshold);
                    }
                }
            }
        }
    }

    fn lower_file(&mut self, file: &File) -> IrFile {
        self.populate_confidence_gates(file);
        self.populate_effect_registry(file);
        let mut imports = Vec::new();
        let mut types = Vec::new();
        let mut tools = Vec::new();
        let mut prompts = Vec::new();
        let mut agents = Vec::new();
        let mut evals = Vec::new();
        let mut tests = Vec::new();
        let mut fixtures = Vec::new();
        let mut mocks = Vec::new();
        let mut servers = Vec::new();
        let mut models = Vec::new();
        let mut connectors = Vec::new();
        let mut actions = Vec::new();
        let mut traces = None;

        for decl in &file.decls {
            let Decl::Import(import) = decl else { continue };
            if import.python_functions.is_empty() { continue; }
            let alias = import.alias.as_ref().map(|a| &a.name).unwrap_or(&import.module);
            let alias_id = self.symbols.lookup_def(alias).expect("resolved Python import");
            for function in &import.python_functions {
                let Some(Binding::Decl(id)) = self.bindings.get(&function.name.span) else {
                    unreachable!("resolved Python function signature")
                };
                let name = self
                    .python_call_names
                    .get(&self.remap_def_id(*id))
                    .cloned()
                    .unwrap_or_else(|| format!("python:{}.{}", import.module, function.name.name));
                let declaration = ToolDecl {
                    name: Ident::new(name.clone(), function.name.span),
                    retired: None,
                    params: function.params.clone(),
                    return_ty: function.return_ty.clone(),
                    return_ownership: None,
                    breaker: None,
                    effect: Effect::Safe,
                    effect_row: import.effect_row.clone(),
                    visibility: corvid_ast::Visibility::Private,
                    span: function.name.span,
                };
                let mut tool = self.lower_tool_with_id(&declaration, *id);
                tool.python_approval_required = corvid_types::effects::effect_row_trust_requires_approval(
                    &import.effect_row, &self.effect_registry,
                ).is_some();
                tool.python = Some(crate::types::IrPythonCall {
                    module: import.module.clone(),
                    member: function.name.name.clone(),
                    alias: alias.clone(),
                    declared_in: self.current_module.map(|module| module.path.clone()),
                    file: None,
                });
                self.python_members.insert((alias_id, function.name.name.clone()), (tool.id, name));
                tools.push(tool);
            }
        }
        for decl in &file.decls {
            match decl {
                Decl::Import(i) => imports.push(self.lower_import(i)),
                Decl::Type(t) => types.push(self.lower_type(t)),
                Decl::Store(_) => {}
                // A table is a record type; its storage travels with each
                // operation (IrExprKind::TableOp).
                Decl::Table(t) => types.push(self.lower_type(&t.record)),
                Decl::Database(_) => {}
                // Followed by `corvid serve` and a compiled binary (L5).
                // An incomplete block is a checker error, so a checked
                // program always has both its location and its keep.
                Decl::Traces(declared) => {
                    traces = Some(match &declared.recording {
                        None => crate::types::IrTraces::Off,
                        Some(recording) => match (&recording.location, &recording.keep) {
                            (Some(location), Some((count, unit, _))) => crate::types::IrTraces::Record {
                                location: location.clone(),
                                keep_seconds: corvid_types::traces::keep_seconds(count, unit).unwrap_or(0),
                                export: recording.export.as_ref().map(|export| export.endpoint_env.clone()),
                                export_auth: recording.export.as_ref().and_then(|export| export.auth.as_ref()).map(lower_connector_auth),
                            },
                            _ => crate::types::IrTraces::Off,
                        },
                    });
                }
                Decl::Tool(t) => tools.push(self.lower_tool(t)),
                Decl::Prompt(p) => prompts.push(self.lower_prompt(p)),
                Decl::Agent(a) => {
                    let agent = self.lower_agent(a);
                    if let Some(spec) = &a.action {
                        actions.push(crate::types::IrAction {
                            name: a.name.name.clone(),
                            agent: agent.id,
                            policy: crate::types::IrRoutePolicy::from_ast(&spec.policy),
                            approval: spec.approval.clone(),
                            assistants: spec.assistants.clone(),
                            runs_at_once: spec.runs_at_once.as_ref().and_then(|declared| u32::try_from(declared.count).ok()),
                            timeout: spec.timeout.clone(),
                            span: spec.span,
                        });
                    }
                    agents.push(agent);
                }
                Decl::Fn(f) => agents.push(self.lower_fn(f)),
                Decl::Eval(e) => evals.push(self.lower_eval(e)),
                Decl::Test(t) => tests.push(self.lower_test(t)),
                Decl::Fixture(f) => fixtures.push(self.lower_fixture(f)),
                Decl::Mock(m) => mocks.push(self.lower_mock(m)),
                Decl::Effect(_) => {}
                Decl::Model(m) => {
                    // Slice 46a: sampling fields made model decls
                    // load-bearing at dispatch. Other fields stay
                    // checker-side (capability routing reads the
                    // AST catalog directly).
                    let get = |key: &str| {
                        m.fields.iter().find_map(|f| {
                            if f.name.name != key {
                                return None;
                            }
                            match &f.value {
                                corvid_ast::DimensionValue::Number(n) => Some(*n),
                                _ => None,
                            }
                        })
                    };
                    let name_of = |key: &str| {
                        m.fields.iter().find_map(|f| match &f.value {
                            corvid_ast::DimensionValue::Name(value) if f.name.name == key => Some(value.clone()),
                            _ => None,
                        })
                    };
                    let cost = |key: &str| {
                        m.fields.iter().find_map(|f| match &f.value {
                            // Exact, as written (exact money XM-1).
                            corvid_ast::DimensionValue::Cost(amount) if f.name.name == key => Some(*amount),
                            _ => None,
                        })
                    };
                    let price = match (cost(corvid_ast::MODEL_INPUT_PRICE_FIELD), cost(corvid_ast::MODEL_OUTPUT_PRICE_FIELD)) {
                        (Some(input_per_million), Some(output_per_million)) => {
                            Some(crate::types::IrModelPrice {
                                input_per_million,
                                output_per_million,
                                cache_read_per_million: cost(corvid_ast::MODEL_CACHE_READ_PRICE_FIELD),
                                cache_write_per_million: cost(corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD),
                                batch_per_million: cost(corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD)
                                    .zip(cost(corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD)),
                            })
                        }
                        _ => None,
                    };
                    models.push(IrModel {
                        name: m.name.name.clone(),
                        temperature: get("temperature"),
                        top_p: get("top_p"),
                        // Read by the rule the `@budget` bound reads it by.
                        max_tokens: corvid_ast::declared_max_tokens(m),
                        context_window: get("context_window").map(|n| n as u64),
                        provider: name_of("provider"),
                        provider_model: name_of("name"),
                        embeds: get("embeds").map(|n| n as u32),
                        speaks: name_of("speaks"),
                        voice: name_of("voice"),
                        draws: name_of("draws"),
                        size: name_of("size"),
                        quality: name_of("quality"),
                        transcribes: m.fields.iter().any(|f| f.name.name == "transcribes" && matches!(f.value, corvid_ast::DimensionValue::Bool(true))),
                        routing: crate::types::IrModelRouting {
                            capability: name_of("capability"),
                            output_format: name_of("output_format"),
                            privacy_tier: name_of("privacy_tier"),
                            jurisdiction: name_of("jurisdiction"),
                            latency_tier: name_of("latency_tier"),
                        },
                        price,
                        span: m.span,
                    });
                }
                Decl::Server(s) => {
                    let server = self.lower_server(s);
                    // Slice 52a: emit a synthetic handler agent per route
                    // so `corvid serve` executes the route body through
                    // the ordinary agent machinery.
                    for (ir_route, ast_route) in server.routes.iter().zip(s.routes.iter()) {
                        if let Some(handler) = self.build_route_handler_agent(ir_route, ast_route) {
                            agents.push(handler);
                        }
                    }
                    servers.push(server);
                }
                Decl::Identity(_) => {
                    // Slice 51g: an identity block is a static auth
                    // configuration surface (providers + session). It
                    // is read from the AST by the application contract
                    // and the auth-runtime wiring, not lowered into
                    // executable IR — the OAuth routes it implies land
                    // in slice 51h.
                }
                Decl::Schedule(_) => {
                    // Phase 38D2: schedules are static audit/runtime
                    // manifests. They do not lower into executable IR
                    // until the scheduler runner slice.
                }
                Decl::Connector(c) => {
                    // 52g-3: each `operation` lowers to a callable IrTool
                    // (so a call to it types + dispatches like any tool)
                    // plus an IrConnector dispatch record carrying the
                    // HTTP metadata the runtime turns into a
                    // `ConnectorRequest`.
                    let connector = self.lower_connector(c, &mut tools);
                    connectors.push(connector);
                }
                Decl::Extend(ext) => {
                    // Lower each method into the appropriate per-kind
                    // IR vector. Methods get
                    // their `DefId` from the resolver's method side
                    // table (NOT the by-name namespace, since two
                    // types can share method names like `total`).
                    let Some(type_def_id) = self.symbols.lookup_def(&ext.type_name.name) else {
                        continue;
                    };
                    let Some(method_table) = self.methods.get(&type_def_id) else {
                        continue;
                    };
                    for method in &ext.methods {
                        let Some(entry) = method_table.get(&method.name().name) else {
                            continue;
                        };
                        match &method.kind {
                            ExtendMethodKind::Tool(t) => {
                                tools.push(self.lower_tool_with_id(t, entry.def_id));
                            }
                            ExtendMethodKind::Prompt(p) => {
                                prompts.push(self.lower_prompt_with_id(p, entry.def_id));
                            }
                            ExtendMethodKind::Agent(a) => {
                                agents.push(self.lower_agent_with_id(a, entry.def_id));
                            }
                        }
                    }
                }
            }
        }

        IrFile {
            root_dir: None,
            source_path: None,
            agent_modules: Default::default(),
            declaration_sources: Default::default(),
            line_starts: Default::default(),
            sources: None,
            import_fingerprint: None,
            imports,
            types,
            tools,
            prompts,
            agents,
            evals,
            tests,
            fixtures,
            mocks,
            servers,
            models,
            connectors,
            actions,
            traces,
            forms: self.form_numbers.take(),
        }
    }

    /// Lower a `connector` block (slice 52g-3). Each `operation` is
    /// appended to `tools` as an ordinary callable `IrTool`, and the
    /// connector's HTTP dispatch metadata (base URL, credentials,
    /// per-operation method/path/body/error-map, reliability) is
    /// returned as an `IrConnector` keyed back to those tools by DefId.
    fn lower_connector(&self, c: &ConnectorDecl, tools: &mut Vec<IrTool>) -> IrConnector {
        let mut operations = Vec::with_capacity(c.operations.len());
        for op in &c.operations {
            let tool_id = self
                .symbols
                .lookup_def(&op.name.name)
                .expect("connector operation missing from symbol table");
            tools.push(self.lower_operation_as_tool(op, tool_id, c.circuit_breaker));
            operations.push(IrOperation {
                name: op.name.name.clone(),
                tool_id: self.remap_def_id(tool_id),
                method: op.method,
                path: op.path.clone(),
                body: op.body.as_ref().map(|b| IrOperationBody {
                    param_name: b.param.name.clone(),
                    encoding: b.encoding,
                }),
                query: op.query.as_ref().map(|q| q.name.clone()),
                url_param: op.url_param.as_ref().map(|u| u.name.clone()),
                response_text: op.response_text,
                streams: op.streams,
                stream_until: op.stream_until.clone(),
                on_failure: op.on_failure.as_ref().map(|v| v.name.clone()),
                bearer_param: op.auth.as_ref().map(|auth| auth.param().name.clone()),
                headers: op
                    .headers
                    .iter()
                    .map(|h| crate::types::IrOperationHeader {
                        name: h.name.clone(),
                        value: match &h.value {
                            corvid_ast::OperationHeaderValue::Param(p) => {
                                crate::types::IrOperationHeaderValue::Param(p.name.clone())
                            }
                            corvid_ast::OperationHeaderValue::Literal(text) => {
                                crate::types::IrOperationHeaderValue::Literal(text.clone())
                            }
                        },
                    })
                    .collect(),
                error_map: op
                    .error_map
                    .iter()
                    .map(|m| IrStatusErrorMapping {
                        status: m.status,
                        variant: m.variant.name.clone(),
                    })
                    .collect(),
                timeout_secs: c.operation_timeout_secs(op),
                mock: op.mock.as_ref().map(|e| self.lower_expr(e)),
                protocol: op.protocol.clone(),
                span: op.span,
            });
        }
        IrConnector {
            name: c.name.name.clone(),
            base_url: c.base_url.clone(),
            auth: c.auth.as_ref().map(lower_connector_auth),
            retry: c.retry,
            rate_limit: c.rate_limit.map(|r| IrRateLimit {
                limit: r.limit,
                window_secs: r.window_secs,
            }),
            circuit_breaker: c.circuit_breaker,
            timeout_secs: c.timeout_secs,
            redirects: c.redirects,
            modes: c.modes.clone(),
            operations,
            span: c.span,
        }
    }

    /// Lower a connector `operation` into a callable `IrTool`. An
    /// operation IS a tool with a declarative HTTP body — same
    /// signature shape (params / effect / effect row / return), so its
    /// effect row composes with budgets / approval / replay / taint
    /// exactly like a hand-written tool's. It carries no circuit
    /// breaker of its own (connector-level reliability lands in 52g-4).
    fn lower_operation_as_tool(
        &self,
        op: &OperationDecl,
        id: DefId,
        circuit_breaker: Option<u64>,
    ) -> IrTool {
        let mut confidence_gate: Option<f64> = None;
        for effect_ref in &op.effect_row.effects {
            if let Some(&threshold) = self.confidence_gates.get(&effect_ref.name.name) {
                confidence_gate = match confidence_gate {
                    Some(current) => Some(current.max(threshold)),
                    None => Some(threshold),
                };
            }
        }
        let produces_grounded = corvid_types::effects::effect_row_is_grounded(
            &op.effect_row,
            &self.effect_registry,
        );
        let effect_names: Vec<String> = op
            .effect_row
            .effects
            .iter()
            .map(|e| e.name.name.clone())
            .collect();
        let effect_refs: Vec<&str> = effect_names.iter().map(|n| n.as_str()).collect();
        let profile = self.effect_registry.compose(&effect_refs);
        let effect_cost = cost_profile_dimension(&profile);
        let effect_reversible = profile_is_reversible(&profile);
        IrTool {
            // The connector's `circuit_breaker: N` becomes the
            // operation-tool's breaker threshold (slice 52g-3c-5), so the
            // existing Tool-arm circuit-breaker machinery trips a
            // repeatedly-failing connector operation for free.
            python: None,
            python_approval_required: false,
            breaker: circuit_breaker,
            id: self.remap_def_id(id),
            name: op.name.name.clone(),
            params: self.lower_params(&op.params),
            return_ty: self.type_ref_to_type(&op.return_ty),
            effect: op.effect,
            effect_names,
            confidence_gate,
            produces_grounded,
            effect_cost,
            effect_reversible,
            span: op.span,
        }
    }

    fn lower_server(&self, s: &ServerDecl) -> IrServer {
        let id = self
            .symbols
            .lookup_def(&s.name.name)
            .expect("server missing from symbol table");
        IrServer {
            id: self.remap_def_id(id),
            name: s.name.name.clone(),
            routes: s.routes.iter().map(|r| self.lower_route(r)).collect(),
            // Checked by the checker, so a lowered retention reads.
            runs_kept_ms: s.runs_kept.as_ref().and_then(|retention| corvid_types::run_retention::kept_millis(retention).ok()),
            retries_answered_ms: s.retries_answered.as_ref().and_then(|kept| corvid_types::run_retention::retries_answered_millis(kept).ok()),
            runs_at_once: s.runs_at_once.as_ref().and_then(|declared| u32::try_from(declared.count).ok()),
            page_language: s.page_language.as_ref().map(|declared| declared.tag.clone()),
            timeout: s.timeout.clone(),
            span: s.span,
        }
    }

    fn lower_route(&self, r: &HttpRouteDecl) -> IrRoute {
        IrRoute {
            method: r.method,
            path: r.path.clone(),
            path_params: r
                .path_params
                .iter()
                .map(|p| IrRoutePathParam {
                    name: p.name.name.clone(),
                    ty: self.type_ref_to_type(&p.ty),
                    span: p.span,
                })
                .collect(),
            query_ty: r.query_ty.as_ref().map(|t| self.type_ref_to_type(t)),
            body_ty: r.body_ty.as_ref().map(|t| self.type_ref_keeping_confidence(t)),
            form_encoded: r.form_encoded,
            response_kind: r.response.kind,
            response_ty: self.type_ref_keeping_confidence(&r.response.ty),
            effect_names: r
                .effect_row
                .effects
                .iter()
                .map(|e| e.name.name.clone())
                .collect(),
            body: self.lower_block(&r.body),
            // A `live` declaration's handler computes its snapshot. It is
            // named apart from a GET route, which may share its path.
            handler_agent: if r.is_live() {
                synthetic_live_agent_name(&r.path)
            } else {
                synthetic_route_agent_name(r.method, &r.path)
            },
            upload_policy: r.upload.clone(),
            approval_policy: r.approval.clone(),
            upload_format: r.body_ty.as_ref().and_then(upload_format_tag),
            policy: r.policy.as_ref().map(crate::types::IrRoutePolicy::from_ast),
            verified: r.verified.as_ref().map(|clause| crate::types::IrWebhookVerification {
                scheme: clause.scheme.name.clone(),
                secret: clause.secret.clone(),
                // The checker refused an unusable window before lowering.
                window_secs: corvid_types::webhook::window_seconds(clause).ok().flatten(),
            }),
            timeout: r.timeout.clone(),
            span: r.span,
        }
    }

    /// Build the synthetic per-route handler agent (slice 52a): params
    /// = `path` / `query` / `body` / `actor` reusing the route's
    /// resolver `LocalId`s, body = the lowered route body. Returns
    /// `None` if the resolver recorded no locals for this route (should
    /// not happen for a well-formed route).
    fn build_route_handler_agent(
        &mut self,
        ir_route: &IrRoute,
        ast_route: &HttpRouteDecl,
    ) -> Option<IrAgent> {
        let locals = self.route_locals.get(&ast_route.span).copied()?;
        let mut params = Vec::new();
        // `path` — a synthetic struct of the declared path params.
        let path_fields: Vec<(String, Type)> = ir_route
            .path_params
            .iter()
            .map(|p| (p.name.clone(), p.ty.clone()))
            .collect();
        params.push(IrParam {
            name: "path".to_string(),
            local_id: locals.path,
            ty: Type::RouteParams(path_fields),
            refinement: None,
            span: ast_route.span,
        });
        if let (Some(query_local), Some(query_ty)) = (locals.query, ir_route.query_ty.clone()) {
            params.push(IrParam {
                name: "query".to_string(),
                local_id: query_local,
                ty: query_ty,
                refinement: None,
                span: ast_route.span,
            });
        }
        if let (Some(body_local), Some(body_ty)) = (locals.body, ir_route.body_ty.clone()) {
            params.push(IrParam {
                name: "body".to_string(),
                local_id: body_local,
                ty: body_ty,
                refinement: None,
                span: ast_route.span,
            });
        }
        if let Some(actor_local) = locals.actor {
            params.push(IrParam {
                name: "actor".to_string(),
                local_id: actor_local,
                ty: match &ast_route.policy {
                    Some(policy) if !policy.requires_auth() => Type::Option(Box::new(actor_route_params_type())),
                    _ => actor_route_params_type(),
                },
                refinement: None,
                span: ast_route.span,
            });
        }

        let id = DefId(self.next_synthetic_def_id);
        self.next_synthetic_def_id += 1;
        Some(IrAgent {
            id,
            name: ir_route.handler_agent.clone(),
            extern_abi: None,
            params,
            return_ty: ir_route.response_ty.clone(),
            cost_budget: None,
            wrapping_arithmetic: self.wrapping_arithmetic,
            is_replayable: false,
            pure_fn: false,
            retry_max_attempts: None,
            retry_backoff_ms: None,
            idempotency_key_param: None,
            body: ir_route.body.clone(),
            span: ast_route.span,
            source_hash: None,
            borrow_sig: None,
        })
    }

    fn lower_import(&self, i: &ImportDecl) -> IrImport {
        let alias_name = i.alias.as_ref().map(|a| a.name.clone());
        let binding_name = alias_name.clone().unwrap_or_else(|| i.module.clone());
        let id = self
            .symbols
            .lookup_def(&binding_name)
            .expect("import binding missing from symbol table");
        let source = match i.source {
            ImportSource::Python => IrImportSource::Python,
            ImportSource::Corvid => IrImportSource::Corvid,
            ImportSource::RemoteCorvid => IrImportSource::RemoteCorvid,
            ImportSource::PackageCorvid => IrImportSource::PackageCorvid,
            ImportSource::Model => IrImportSource::Model,
        };
        IrImport {
            id,
            source,
            module: i.module.clone(),
            content_hash: i.content_hash.as_ref().map(|hash| IrImportContentHash {
                algorithm: hash.algorithm.clone(),
                hex: hash.hex.clone(),
            }),
            alias: alias_name,
            span: i.span,
            model: None,
            declared_in: self.current_module.map(|module| module.path.clone()),
        }
    }

    fn lower_eval(&self, e: &EvalDecl) -> IrEval {
        let id = self
            .symbols
            .lookup_def(&e.name.name)
            .expect("eval missing from symbol table");
        IrEval {
            id: self.remap_def_id(id),
            name: e.name.name.clone(),
            approvals: e.approvals,
            body: self.lower_block(&e.body),
            assertions: e
                .assertions
                .iter()
                .map(|assertion| self.lower_eval_assert(assertion))
                .collect(),
            span: e.span,
        }
    }

    fn lower_eval_assert(&self, assertion: &EvalAssert) -> IrEvalAssert {
        match assertion {
            EvalAssert::Value {
                expr,
                confidence,
                runs,
                span,
            } => IrEvalAssert::Value {
                expr: self.lower_expr(expr),
                confidence: *confidence,
                runs: *runs,
                span: *span,
            },
            EvalAssert::Snapshot { expr, span } => IrEvalAssert::Snapshot {
                expr: self.lower_expr(expr),
                span: *span,
            },
            EvalAssert::Called { tool, span } => {
                let def_id = match self.bindings.get(&tool.span) {
                    Some(Binding::Decl(def_id)) => *def_id,
                    _ => panic!("eval called assertion missing resolved callable"),
                };
                IrEvalAssert::Called {
                    def_id: self.remap_def_id(def_id),
                    name: tool.name.clone(),
                    span: *span,
                }
            }
            EvalAssert::Approved { label, span } => IrEvalAssert::Approved {
                label: label.name.clone(),
                span: *span,
            },
            EvalAssert::StopsAt { call, label, span } => IrEvalAssert::StopsAt {
                call: self.lower_expr(call),
                label: label.name.clone(),
                span: *span,
            },
            EvalAssert::Refused { call, because, span } => IrEvalAssert::Refused {
                call: self.lower_expr(call),
                because: *because,
                span: *span,
            },
            EvalAssert::Similar {
                expr,
                expected,
                min,
                span,
            } => IrEvalAssert::Similar {
                expr: self.lower_expr(expr),
                expected: self.lower_expr(expected),
                min: *min,
                span: *span,
            },
            EvalAssert::Judged {
                expr,
                criteria,
                min,
                span,
            } => IrEvalAssert::Judged {
                expr: self.lower_expr(expr),
                criteria: criteria.clone(),
                min: *min,
                span: *span,
            },
            EvalAssert::Cost { op, bound, span } => IrEvalAssert::Cost {
                op: *op,
                bound: *bound,
                span: *span,
            },
            EvalAssert::Ordering {
                before,
                after,
                span,
            } => {
                let before_id = match self.bindings.get(&before.span) {
                    Some(Binding::Decl(def_id)) => *def_id,
                    _ => panic!("eval ordering assertion missing resolved `before` callable"),
                };
                let after_id = match self.bindings.get(&after.span) {
                    Some(Binding::Decl(def_id)) => *def_id,
                    _ => panic!("eval ordering assertion missing resolved `after` callable"),
                };
                IrEvalAssert::Ordering {
                    before_id: self.remap_def_id(before_id),
                    before_name: before.name.clone(),
                    after_id: self.remap_def_id(after_id),
                    after_name: after.name.clone(),
                    span: *span,
                }
            }
        }
    }

    fn lower_type(&self, t: &TypeDecl) -> IrType {
        let id = self
            .symbols
            .lookup_def(&t.name.name)
            .expect("type missing from symbol table");
        let fields = t
            .fields
            .iter()
            .map(|f| {
                let key = corvid_ast::json_key(&f.name.name, f.json_key.as_deref(), t.json_case);
                let ty = self.type_ref_keeping_confidence(&f.ty);
                IrField {
                    name: f.name.name.clone(),
                    refinement: self.lowered_refinement(&f.refinement, &ty),
                    ty,
                    label: f.label.clone(),
                    json_key: (key != f.name.name).then_some(key),
                    span: f.span,
                }
            })
            .collect();
        let variants = t
            .variants
            .iter()
            .map(|v| IrEnumVariant {
                name: v.name.name.clone(),
                fields: v
                    .fields
                    .iter()
                    .map(|f| {
                        let ty = self.type_ref_keeping_confidence(&f.ty);
                        IrField {
                            name: f.name.name.clone(),
                            refinement: self.lowered_refinement(&f.refinement, &ty),
                            ty,
                            label: None,
                            json_key: None,
                            span: f.span,
                        }
                    })
                    .collect(),
                status: v.status.and_then(|status| u16::try_from(status).ok()),
                span: v.span,
            })
            .collect();
        IrType {
            id: self.remap_def_id(id),
            name: t.name.name.clone(),
            fields,
            variants,
            span: t.span,
        }
    }

    fn lower_tool(&self, t: &ToolDecl) -> IrTool {
        let id = self
            .symbols
            .lookup_def(&t.name.name)
            .expect("tool missing from symbol table");
        self.lower_tool_with_id(t, id)
    }

    /// Lower a tool decl whose DefId was allocated outside
    /// the by-name namespace (i.e. it's a method inside an `extend`
    /// block, looked up via the methods side-table rather than by
    /// name).
    fn lower_tool_with_id(&self, t: &ToolDecl, id: DefId) -> IrTool {
        // If any of the tool's declared effects has `autonomous_if_confident(T)`,
        // carry the strictest threshold as the confidence gate.
        let mut confidence_gate: Option<f64> = None;
        for effect_ref in &t.effect_row.effects {
            if let Some(&threshold) = self.confidence_gates.get(&effect_ref.name.name) {
                confidence_gate = match confidence_gate {
                    Some(current) => Some(current.max(threshold)),
                    None => Some(threshold),
                };
            }
        }

        let produces_grounded = corvid_types::effects::effect_row_is_grounded(
            &t.effect_row,
            &self.effect_registry,
        );
        let effect_names: Vec<String> = t
            .effect_row
            .effects
            .iter()
            .map(|e| e.name.name.clone())
            .collect();
        // Composed cost + reversibility, pre-computed from the registry
        // for effect-aware `parallel` scheduling (slice 52d-1).
        let effect_refs: Vec<&str> = effect_names.iter().map(|n| n.as_str()).collect();
        let profile = self.effect_registry.compose(&effect_refs);
        let effect_cost = cost_profile_dimension(&profile);
        let effect_reversible = profile_is_reversible(&profile);
        IrTool {
            python: None,
            python_approval_required: false,
            breaker: t.breaker,
            id: self.remap_def_id(id),
            name: t.name.name.clone(),
            params: self.lower_params(&t.params),
            return_ty: self.type_ref_to_type(&t.return_ty),
            effect: t.effect,
            effect_names,
            confidence_gate,
            produces_grounded,
            effect_cost,
            effect_reversible,
            span: t.span,
        }
    }

    fn lower_prompt(&self, p: &PromptDecl) -> IrPrompt {
        let id = self
            .symbols
            .lookup_def(&p.name.name)
            .expect("prompt missing from symbol table");
        self.lower_prompt_with_id(p, id)
    }

    fn lower_prompt_with_id(&self, p: &PromptDecl, id: DefId) -> IrPrompt {
        let cites_strictly_param = p.cites_strictly.as_ref().and_then(|param_name| {
            p.params
                .iter()
                .position(|param| param.name.name == *param_name)
        });
        // Conversation history (46c): a param typed List<AiMessage>
        // is the history surface (syntactic recognition by type
        // name — works for the std/ai import and local decls alike;
        // the VM validates role/content at runtime). The CHECKER
        // enforces at-most-one and the no-interpolation rule.
        let lowered_params = self.lower_params(&p.params);
        let history_param = p.params.iter().position(param_is_history);
        let effect_names: Vec<String> = p
            .effect_row
            .effects
            .iter()
            .map(|e| e.name.name.clone())
            .collect();
        let effect_refs: Vec<&str> = effect_names.iter().map(|name| name.as_str()).collect();
        let profile = self.effect_registry.compose(&effect_refs);
        let route = p
            .route
            .as_ref()
            .map(|rt| self.lower_route_arms(&rt.arms))
            .unwrap_or_default();
        let progressive = p
            .progressive
            .as_ref()
            .map(|chain| self.lower_progressive_stages(&chain.stages))
            .unwrap_or_default();
        let rollout = p.rollout.as_ref().and_then(|spec| {
            let variant = self.remap_def_id(self.symbols.lookup_def(&spec.variant.name)?);
            let baseline = self.remap_def_id(self.symbols.lookup_def(&spec.baseline.name)?);
            Some(IrRolloutSpec {
                variant_percent: spec.variant_percent,
                variant_def_id: variant,
                variant_name: spec.variant.name.clone(),
                baseline_def_id: baseline,
                baseline_name: spec.baseline.name.clone(),
                span: spec.span,
            })
        });
        let ensemble = p.ensemble.as_ref().map(|spec| {
            let members = spec
                .models
                .iter()
                .filter_map(|model| {
                    let def_id = self.symbols.lookup_def(&model.name)?;
                    Some(IrEnsembleMember {
                        def_id: self.remap_def_id(def_id),
                        name: model.name.clone(),
                        span: model.span,
                    })
                })
                .collect();
            let vote = match spec.vote {
                corvid_ast::VoteStrategy::Majority => IrVoteStrategy::Majority,
            };
            let weighting = spec.weighting.map(|weighting| match weighting {
                corvid_ast::EnsembleWeighting::AccuracyHistory => {
                    IrEnsembleWeighting::AccuracyHistory
                }
            });
            let disagreement_escalation = spec.disagreement_escalation.as_ref().and_then(|model| {
                let def_id = self.symbols.lookup_def(&model.name)?;
                Some(IrEnsembleMember {
                    def_id: self.remap_def_id(def_id),
                    name: model.name.clone(),
                    span: model.span,
                })
            });
            IrEnsembleSpec {
                models: members,
                vote,
                weighting,
                disagreement_escalation,
                span: spec.span,
            }
        });
        let adversarial = p.adversarial.as_ref().and_then(|spec| {
            let proposer = self.remap_def_id(self.symbols.lookup_def(&spec.proposer.name)?);
            let challenger = self.remap_def_id(self.symbols.lookup_def(&spec.challenger.name)?);
            let adjudicator = self.remap_def_id(self.symbols.lookup_def(&spec.adjudicator.name)?);
            Some(IrAdversarialSpec {
                proposer_def_id: proposer,
                proposer_name: spec.proposer.name.clone(),
                challenger_def_id: challenger,
                challenger_name: spec.challenger.name.clone(),
                adjudicator_def_id: adjudicator,
                adjudicator_name: spec.adjudicator.name.clone(),
                span: spec.span,
            })
        });
        let produces_grounded = corvid_types::effects::effect_row_is_grounded(
            &p.effect_row,
            &self.effect_registry,
        );
        IrPrompt {
            id: self.remap_def_id(id),
            name: p.name.name.clone(),
            declared_in: self.current_module.map(|module| module.path.clone()),
            params: lowered_params,
            return_ty: self.type_ref_to_type(&p.return_ty),
            template: p.template.clone(),
            messages: p
                .messages
                .iter()
                .map(|m| IrPromptMessage {
                    role: m.role.clone(),
                    template: m.template.clone(),
                })
                .collect(),
            history_param,
            effect_names,
            effect_cost: cost_profile_dimension(&profile),
            effect_confidence: confidence_profile_dimension(&profile),
            produces_grounded,
            cites_strictly_param,
            min_confidence: p.stream.min_confidence,
            temperature: p.stream.temperature,
            top_p: p.stream.top_p,
            repair_attempts: p.stream.repair,
            provider_cache: p.stream.provider_cache.is_some(),
            batch: p.stream.batch.is_some(),
            judged_guard: p
                .stream
                .judged
                .as_ref()
                .map(|g| (g.criteria.clone(), g.min)),
            max_tokens: p.stream.max_tokens,
            backpressure: p.stream.backpressure.clone(),
            escalate_to: p
                .stream
                .escalate_to
                .as_ref()
                .map(|model| model.name.clone()),
            calibrated: p.calibrated,
            cacheable: p.cacheable,
            capability_required: p.capability_required.as_ref().map(|c| c.name.clone()),
            output_format_required: p.output_format_required.as_ref().map(|f| f.name.clone()),
            route,
            progressive,
            rollout,
            ensemble,
            adversarial,
            span: p.span,
        }
    }

    fn lower_progressive_stages(
        &self,
        stages: &[corvid_ast::ProgressiveStage],
    ) -> Vec<IrProgressiveStage> {
        let mut out = Vec::with_capacity(stages.len());
        for stage in stages {
            let Some(def_id) = self.symbols.lookup_def(&stage.model.name) else {
                continue;
            };
            out.push(IrProgressiveStage {
                model_def_id: self.remap_def_id(def_id),
                model_name: stage.model.name.clone(),
                threshold: stage.threshold,
                span: stage.span,
            });
        }
        out
    }

    fn lower_route_arms(&self, arms: &[corvid_ast::RouteArm]) -> Vec<IrRouteArm> {
        use corvid_ast::RoutePattern;
        let mut out = Vec::with_capacity(arms.len());
        for arm in arms {
            let pattern = match &arm.pattern {
                RoutePattern::Wildcard { .. } => IrRoutePattern::Wildcard,
                RoutePattern::Guard(expr) => IrRoutePattern::Guard(self.lower_expr(expr)),
            };
            // Arms whose model ident didn't resolve to a Decl::Model
            // were already flagged by the checker. At IR time we
            // best-effort resolve again; unresolved arms are skipped
            // so IR doesn't carry broken references.
            let Some(def_id) = self.symbols.lookup_def(&arm.model.name) else {
                continue;
            };
            out.push(IrRouteArm {
                pattern,
                model_def_id: self.remap_def_id(def_id),
                model_name: arm.model.name.clone(),
                span: arm.span,
            });
        }
        out
    }

    fn lower_agent(&mut self, a: &AgentDecl) -> IrAgent {
        let id = self
            .symbols
            .lookup_def(&a.name.name)
            .expect("agent missing from symbol table");
        self.lower_agent_with_id(a, id)
    }

    fn lower_agent_with_id(&mut self, a: &AgentDecl, id: DefId) -> IrAgent {
        let previous_wrapping = self.wrapping_arithmetic;
        self.wrapping_arithmetic = AgentAttribute::is_wrapping(&a.attributes);
        let body = self.lower_block(&a.body);
        self.wrapping_arithmetic = previous_wrapping;
        IrAgent {
            id: self.remap_def_id(id),
            name: a.name.name.clone(),
            extern_abi: a.extern_abi.map(|abi| match abi {
                ExternAbi::C => IrExternAbi::C,
            }),
            // An action's inputs arrive, and its result leaves, as JSON,
            // so a declared `Uncertain<T>` is kept on them and crosses
            // with its confidence, as a route's body and response do
            // (CV-6b). Any other agent's are read as their `T`.
            params: if a.action.is_some() {
                self.keep_uncertain.set(true);
                let params = self.lower_params(&a.params);
                self.keep_uncertain.set(false);
                params
            } else {
                self.lower_params(&a.params)
            },
            return_ty: if a.action.is_some() {
                self.type_ref_keeping_confidence(&a.return_ty)
            } else {
                self.type_ref_to_type(&a.return_ty)
            },
            cost_budget: agent_cost_budget(a),
            wrapping_arithmetic: AgentAttribute::is_wrapping(&a.attributes),
            is_replayable: AgentAttribute::is_replayable(&a.attributes),
            pure_fn: false,
            retry_max_attempts: a.attributes.iter().find_map(|attr| match attr {
                AgentAttribute::Retry { max_attempts, .. } => Some(*max_attempts),
                _ => None,
            }),
            retry_backoff_ms: a.attributes.iter().find_map(|attr| match attr {
                AgentAttribute::Retry {
                    backoff: Some(corvid_ast::Backoff::Linear(ms)),
                    ..
                } => Some((false, *ms)),
                AgentAttribute::Retry {
                    backoff: Some(corvid_ast::Backoff::Exponential(ms)),
                    ..
                } => Some((true, *ms)),
                _ => None,
            }),
            idempotency_key_param: a.attributes.iter().find_map(|attr| match attr {
                AgentAttribute::Idempotency { key, .. } => Some(key.name.clone()),
                _ => None,
            }),
            body,
            span: a.span,
            source_hash: crate::source_hash::source_hash_of(self.source, a.span),
            // Populated by corvid-codegen-cl's ownership pass. `None`
            // at lowering time means "every parameter is
            // Owned" at codegen (matches pre-17b semantics).
            borrow_sig: None,
        }
    }

    /// `fn` pure function (slice 45r): shares the agent IR with
    /// `pure_fn: true`. No attributes, no effect row, no extern ABI
    /// — the checker proved the body effect-free.
    fn lower_fn(&mut self, f: &corvid_ast::FnDecl) -> IrAgent {
        let id = self
            .symbols
            .lookup_def(&f.name.name)
            .expect("fn missing from symbol table");
        IrAgent {
            id: self.remap_def_id(id),
            name: f.name.name.clone(),
            extern_abi: None,
            params: self.lower_params(&f.params),
            return_ty: self.type_ref_to_type(&f.return_ty),
            cost_budget: None,
            wrapping_arithmetic: false,
            is_replayable: false,
            pure_fn: true,
            retry_max_attempts: None,
            retry_backoff_ms: None,
            idempotency_key_param: None,
            body: self.lower_block(&f.body),
            span: f.span,
            source_hash: crate::source_hash::source_hash_of(self.source, f.span),
            borrow_sig: None,
        }
    }

    fn populate_effect_registry(&mut self, file: &File) {
        let decls: Vec<_> = file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Effect(effect) => Some(effect.clone()),
                _ => None,
            })
            .collect();
        self.effect_registry = EffectRegistry::from_decls(&decls);
    }

    fn lower_params(&self, ps: &[Param]) -> Vec<IrParam> {
        ps.iter()
            .map(|p| {
                let local_id = match self.bindings.get(&p.name.span) {
                    Some(Binding::Local(id)) => *id,
                    _ => LocalId(u32::MAX), // should not happen post-resolve
                };
                let ty = self.type_ref_to_type(&p.ty);
                IrParam {
                    name: p.name.name.clone(),
                    local_id,
                    refinement: self.lowered_refinement(&p.refinement, &ty),
                    ty,
                    span: p.span,
                }
            })
            .collect()
    }

    fn lower_block(&self, b: &Block) -> IrBlock {
        IrBlock {
            stmts: b.stmts.iter().map(|s| self.lower_stmt(s)).collect(),
            span: b.span,
        }
    }

    fn lower_stmt(&self, s: &Stmt) -> IrStmt {
        match s {
            Stmt::Let {
                name, value, span, ..
            } => {
                let local_id = match self.bindings.get(&name.span) {
                    Some(Binding::Local(id)) => *id,
                    _ => LocalId(u32::MAX),
                };
                let lowered_value = self.lower_expr(value);
                IrStmt::Let {
                    local_id,
                    name: name.name.clone(),
                    ty: lowered_value.ty.clone(),
                    value: lowered_value,
                    span: *span,
                }
            }
            Stmt::Return { value, status, span } => IrStmt::Return {
                value: value.as_ref().map(|e| self.lower_expr(e)),
                // The checker refused any other number before lowering.
                status: status.and_then(|status| status.refusal()),
                span: *span,
            },
            Stmt::Yield { value, span } => IrStmt::Yield {
                value: self.lower_expr(value),
                span: *span,
            },
            Stmt::If {
                cond,
                then_block,
                else_block,
                span,
            } => IrStmt::If {
                cond: self.lower_expr(cond),
                then_block: self.lower_block(then_block),
                else_block: else_block.as_ref().map(|b| self.lower_block(b)),
                span: *span,
            },
            Stmt::For {
                var,
                iter,
                body,
                span,
            } => {
                let var_local = match self.bindings.get(&var.span) {
                    Some(Binding::Local(id)) => *id,
                    _ => LocalId(u32::MAX),
                };
                IrStmt::For {
                    var_local,
                    var_name: var.name.clone(),
                    iter: self.lower_expr(iter),
                    body: self.lower_block(body),
                    walks_its_own_copy: false,
                    span: *span,
                }
            }
            Stmt::Parallel { arms, span } => IrStmt::Parallel {
                arms: arms
                    .iter()
                    .map(|arm| IrParallelArm {
                        name: arm.name.name.clone(),
                        local_id: match self.bindings.get(&arm.name.span) {
                            Some(Binding::Local(id)) => *id,
                            _ => LocalId(u32::MAX),
                        },
                        call: self.lower_expr(&arm.call),
                        span: arm.span,
                    })
                    .collect(),
                span: *span,
            },
            Stmt::Destructure {
                pattern,
                value,
                span,
            } => {
                let value = self.lower_expr(value);
                let mut bindings = Vec::new();
                self.destructure_bindings(pattern, &value.ty, &mut Vec::new(), &mut bindings);
                IrStmt::Destructure {
                    value,
                    bindings,
                    span: *span,
                }
            }
            Stmt::While { cond, body, span } => IrStmt::While {
                cond: self.lower_expr(cond),
                body: self.lower_block(body),
                span: *span,
            },
            Stmt::Atomic { body, span } => {
                // The checker proved every table here, in this module or in
                // the agents it calls in others, lives in one database.
                let view = corvid_types::table_ops::ModuleView {
                    file: self.file,
                    symbols: self.symbols,
                    bindings: self.bindings,
                    module: self.current_module,
                };
                let database = corvid_types::table_ops::atomic_databases(body, view, self.module_resolution)
                    .first()
                    .and_then(|database| ir_database(database));
                IrStmt::Atomic { database, body: self.lower_block(body), span: *span }
            }
            Stmt::Break { span } => IrStmt::Break { span: *span },
            Stmt::Continue { span } => IrStmt::Continue { span: *span },
            Stmt::Pass { span } => IrStmt::Pass { span: *span },
            // Place assignment (45b): decompose the target into a root
            // local + a Field/Index path. The checker guarantees the
            // root is a local binding.
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => {
                let mut path_rev: Vec<IrPathSeg> = Vec::new();
                let mut root = target;
                loop {
                    match root {
                        Expr::FieldAccess { target, field, .. } => {
                            path_rev.push(IrPathSeg::Field(field.name.clone()));
                            root = target;
                        }
                        Expr::Index { target, index, .. } => {
                            path_rev.push(IrPathSeg::Index(self.lower_expr(index)));
                            root = target;
                        }
                        _ => break,
                    }
                }
                let (local_id, name) = match root {
                    Expr::Ident { name, .. } => (
                        match self.bindings.get(&name.span) {
                            Some(Binding::Local(id)) => *id,
                            _ => LocalId(u32::MAX),
                        },
                        name.name.clone(),
                    ),
                    // The checker rejected non-local roots; emit a
                    // sentinel so downstream stays total.
                    _ => (LocalId(u32::MAX), "<invalid>".to_string()),
                };
                path_rev.reverse();
                IrStmt::Assign {
                    local_id,
                    root_ty: self.remap_value_type(self.types.get(&root.span()).cloned().unwrap_or(Type::Unknown)),
                    name,
                    path: path_rev,
                    op: *op,
                    value: self.lower_expr(value),
                    span: *span,
                }
            }
            Stmt::Approve { action, by, span } => {
                let (label, args) = self.extract_approve_action(action);
                IrStmt::Approve {
                    label,
                    args,
                    by: by.clone(),
                    span: *span,
                }
            }
            Stmt::Expr { expr, span } => IrStmt::Expr {
                expr: self.lower_expr(expr),
                span: *span,
            },
        }
    }

    fn extract_approve_action(&self, action: &Expr) -> (String, Vec<IrExpr>) {
        if let Expr::Call { callee, args, .. } = action {
            if let Some((_, name)) = self.python_member(callee) {
                return (name.clone(), args.iter().map(|arg| self.lower_expr(arg)).collect());
            }
            if let Expr::Ident { name, .. } = &**callee {
                let lowered_args: Vec<IrExpr> = args.iter().map(|a| self.lower_expr(a)).collect();
                return (name.name.clone(), lowered_args);
            }
        }
        // Non-call or non-ident callee: synthesize a label.
        ("<unknown>".to_string(), Vec::new())
    }

    fn lower_expr(&self, e: &Expr) -> IrExpr {
        // Expression types come from the checker (`checked.types`),
        // which records imported structs under their original
        // per-module DefId. Remap to the cross-module id so every
        // imported-struct *type* in the IR — signatures (G0-1) and
        // expression types alike — keys the merged `ir.types` layout
        // table. Without this, native field access would index the
        // table with the wrong id.
        let ty = self.remap_value_type(
            self.types.get(&e.span()).cloned().unwrap_or(Type::Unknown),
        );
        if matches!(ty, Type::Function { .. }) && matches!(e, Expr::Ident { .. } | Expr::FieldAccess { .. }) {
            if let Some(target) = self.imported_calls.get(&e.span()) {
                return IrExpr {
                    kind: IrExprKind::Decl { def_id: self.remap_imported_target(target), name: target.name.clone() },
                    ty,
                    span: e.span(),
                };
            }
        }
        let kind = match e {
            // B06 — a number literal the checker typed `Decimal`, read
            // from its source digits by the parser the checker used.
            Expr::Literal { value, .. } if matches!(ty, Type::Decimal) => {
                IrExprKind::Literal(IrLiteral::Decimal(
                    corvid_types::number_literal_text(value)
                        .and_then(|text| corvid_decimal::Decimal::parse(&text).ok())
                        // Unreachable for a program that checked: the
                        // checker reports a literal with no exact value.
                        .unwrap_or(corvid_decimal::Decimal::ZERO),
                ))
            }
            // An integer literal the checker typed `Float` (exact by its check).
            Expr::Literal { value: Literal::Int(n), .. } if matches!(ty, Type::Float) => {
                IrExprKind::Literal(IrLiteral::Float(*n as f64))
            }
            // B06 — string literals the checker typed `Currency` or
            // `Locale`, read with the parser the checker used.
            Expr::Literal { value: Literal::String(code), .. } if matches!(ty, Type::Currency) => {
                match corvid_currency::Currency::parse(code) {
                    Ok(currency) => IrExprKind::Literal(IrLiteral::Currency(currency)),
                    // Unreachable for a program that checked.
                    Err(_) => IrExprKind::Literal(IrLiteral::String(code.clone())),
                }
            }
            Expr::Literal { value: Literal::String(tag), .. } if matches!(ty, Type::Locale) => {
                match corvid_currency::Locale::parse(tag) {
                    Ok(locale) => IrExprKind::Literal(IrLiteral::Locale(locale)),
                    Err(_) => IrExprKind::Literal(IrLiteral::String(tag.clone())),
                }
            }
            // B06 — a string literal the checker typed `TimeZone`, looked
            // up with the parser the checker used.
            Expr::Literal { value: Literal::String(name), .. } if matches!(ty, Type::TimeZone) => {
                IrExprKind::Literal(IrLiteral::TimeZone(
                    // Unreachable for a program that checked: the checker
                    // reports an unknown zone name.
                    corvid_time::TimeZone::parse(name).unwrap_or(corvid_time::TimeZone::UTC),
                ))
            }
            Expr::Literal { value, .. } => IrExprKind::Literal(match value {
                Literal::Int(n) => IrLiteral::Int(*n),
                Literal::Float { value: f, .. } => IrLiteral::Float(*f),
                Literal::String(s) => IrLiteral::String(s.clone()),
                Literal::Bool(b) => IrLiteral::Bool(*b),
                Literal::Nothing => IrLiteral::Nothing,
                // The checker read the same text with the same function,
                // so a program that checked always has the value.
                Literal::Duration { count, unit } => IrLiteral::Duration(
                    corvid_types::duration_literal_value(count, unit).unwrap_or(corvid_time::Duration::ZERO),
                ),
            }),
            Expr::Ident { name, .. } => self.lower_ident(name),
            Expr::StructLiteral {
                name,
                fields,
                spread,
                ..
            } => {
                // The checker recorded the (alias-expanded) struct
                // type on this expression's span.
                let written = self.types.get(&e.span());
                let def_id = match written.map(|ty| self.remap_struct_type(ty.clone())) {
                    Some(Type::Struct(id)) => id,
                    _ => corvid_types::UNRESOLVED_DEF_ID,
                };
                // A record from another file goes by the name it has there,
                // whatever `use ... as` calls it here.
                let type_name = match written {
                    Some(Type::ImportedStruct(imported)) => imported.name.clone(),
                    _ => name.name.clone(),
                };
                IrExprKind::StructLiteral {
                    def_id,
                    type_name,
                    fields: fields
                        .iter()
                        .map(|f| {
                            let value = match &f.value {
                                Some(v) => self.lower_expr(v),
                                // Shorthand reads the local of the
                                // same name, with the type the checker
                                // gave that read.
                                None => self.without_what_ends_here(IrExpr {
                                    kind: match self.bindings.get(&f.name.span) {
                                        Some(Binding::Local(id)) => IrExprKind::Local {
                                            local_id: *id,
                                            name: f.name.name.clone(),
                                        },
                                        _ => IrExprKind::Local {
                                            local_id: LocalId(u32::MAX),
                                            name: f.name.name.clone(),
                                        },
                                    },
                                    ty: self.remap_value_type(self.types.get(&f.name.span).cloned().unwrap_or(Type::Unknown)),
                                    span: f.name.span,
                                }),
                            };
                            (f.name.name.clone(), value)
                        })
                        .chain(
                            // A row built without `revision` and without
                            // a base has never been stored (B09).
                            (spread.is_none()
                                && self.table_named(name).is_some()
                                && !fields.iter().any(|f| f.name.name == corvid_ast::TableDecl::REVISION_FIELD))
                            .then(|| (corvid_ast::TableDecl::REVISION_FIELD.to_string(), zero_revision(name.span))),
                        )
                        .collect(),
                    spread: spread.as_ref().map(|s| Box::new(self.lower_expr(s))),
                }
            }
            Expr::ParallelFor { var, iterable, limit, body, .. } => IrExprKind::ParallelFor {
                var_local: match self.bindings.get(&var.span) {
                    Some(Binding::Local(id)) => *id,
                    _ => LocalId(u32::MAX),
                },
                var_name: var.name.clone(),
                iterable: Box::new(self.lower_expr(iterable)),
                limit: Box::new(self.lower_expr(limit)),
                body: Box::new(self.lower_expr(body)),
            },
            Expr::Lambda { params, body, .. } => IrExprKind::Lambda {
                params: params
                    .iter()
                    .map(|p| IrLambdaParam {
                        local_id: match self.bindings.get(&p.name.span) {
                            Some(Binding::Local(id)) => *id,
                            _ => LocalId(u32::MAX),
                        },
                        name: p.name.name.clone(),
                    })
                    .collect(),
                body: Box::new(self.lower_expr(body)),
                source_hash: crate::source_hash::source_hash_of(self.source, e.span()),
            },
            Expr::Call { callee, args, .. } => {
                if let Some(initial) = e.browser_state_initializer().filter(|value|
                    matches!(self.types.get(&value.span()), Some(Type::List(_)))) {
                    self.lower_expr(initial).kind
                } else {
                    self.lower_call(callee, args)
                }
            }
            // `lib.Red`: a unit variant of a sum type the module declares.
            Expr::FieldAccess { field, .. } if self.module_variant(&e.span()).is_some() => {
                let (def_id, variant_index) = self.module_variant(&e.span()).expect("checked by the guard");
                IrExprKind::Call {
                    kind: IrCallKind::EnumConstructor { def_id, variant_index },
                    callee_name: field.name.clone(),
                    args: Vec::new(),
                }
            }
            Expr::FieldAccess { target, field, .. } => IrExprKind::FieldAccess {
                target: Box::new(self.lower_expr(target)),
                field: field.name.clone(),
            },
            Expr::Index { target, index, .. } => IrExprKind::Index {
                target: Box::new(self.lower_expr(target)),
                index: Box::new(self.lower_expr(index)),
            },
            Expr::BinOp {
                op,
                left,
                right,
                span,
            } => {
                let left = Box::new(self.lower_expr(left));
                let right = Box::new(self.lower_expr(right));
                if self.wrapping_arithmetic && is_wrapping_int_binop(*op, self.types.get(span)) {
                    IrExprKind::WrappingBinOp {
                        op: *op,
                        left,
                        right,
                    }
                } else {
                    IrExprKind::BinOp {
                        op: *op,
                        left,
                        right,
                    }
                }
            }
            Expr::UnOp { op, operand, span } => {
                // Unary `+` (45q) is numeric identity: the CHECKER
                // enforced Int/Float; lowering elides it entirely,
                // so no backend or interpreter arm exists for it.
                if matches!(op, UnaryOp::Pos) {
                    return self.lower_expr(operand);
                }
                let operand = Box::new(self.lower_expr(operand));
                if self.wrapping_arithmetic && is_wrapping_int_unop(*op, self.types.get(span)) {
                    IrExprKind::WrappingUnOp { op: *op, operand }
                } else {
                    IrExprKind::UnOp { op: *op, operand }
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => IrExprKind::Match {
                scrutinee: Box::new(self.lower_expr(scrutinee)),
                arms: arms
                    .iter()
                    .map(|arm| IrMatchArm {
                        pattern: self.lower_pattern(&arm.pattern),
                        guard: arm.guard.as_ref().map(|g| self.lower_expr(g)),
                        body: self.lower_expr(&arm.body),
                        span: arm.span,
                    })
                    .collect(),
            },
            Expr::MapLiteral { entries, .. } => IrExprKind::MapLiteral {
                keys: entries.iter().map(|(k, _)| self.lower_expr(k)).collect(),
                values: entries.iter().map(|(_, v)| self.lower_expr(v)).collect(),
            },
            Expr::List { items, .. } => IrExprKind::List {
                items: items.iter().map(|i| self.lower_expr(i)).collect(),
            },
            Expr::TryPropagate { inner, .. } => IrExprKind::TryPropagate {
                inner: Box::new(self.lower_expr(inner)),
            },
            Expr::TrustBoundary { inner, .. } => IrExprKind::TrustBoundary {
                inner: Box::new(self.lower_expr(inner)),
            },
            Expr::TryRetry {
                body,
                attempts,
                backoff,
                timeout_ms,
                fallback,
                failure,
                ..
            } => IrExprKind::TryRetry {
                body: Box::new(self.lower_expr(body)),
                attempts: *attempts,
                backoff: *backoff,
                timeout_ms: *timeout_ms,
                fallback: fallback.as_ref().map(|f| Box::new(self.lower_expr(f))),
                failure: failure.as_ref().and_then(|name| match self.bindings.get(&name.span) {
                    Some(Binding::Local(local)) => Some(*local),
                    _ => None,
                }),
            },
            Expr::Replay {
                trace,
                arms,
                else_body,
                ..
            } => IrExprKind::Replay {
                trace: Box::new(self.lower_expr(trace)),
                arms: arms.iter().map(|arm| self.lower_replay_arm(arm)).collect(),
                else_body: Box::new(self.lower_expr(else_body)),
            },
        };
        // A JSON decode reads its target type from `ty` at run time, as a
        // declared type is read: from the checker's own type, so no id is
        // moved twice.
        let ty = match &kind {
            IrExprKind::BuiltinMethod {
                kind: corvid_types::BuiltinMethodKind::JsonDecode | corvid_types::BuiltinMethodKind::JsonDecodeStrict,
                ..
            } => self.remap_struct_type_deep(self.types.get(&e.span()).cloned().unwrap_or(Type::Unknown)),
            _ => ty,
        };
        let lowered = IrExpr {
            kind,
            ty: ty.clone(),
            span: e.span(),
        };
        self.without_what_ends_here(lowered)
    }

    /// `lowered` without the source or the confidence that ends where it is
    /// written. Provenance Propagation D5 (slice 7b): if the typechecker
    /// flagged its span as a silent `Grounded<T> -> T` coercion site, it is
    /// wrapped in `UnwrapGrounded` so the discard is IR-visible. The inner
    /// `IrExpr` keeps its `Grounded<T>` IR type; the wrapper's outer type is
    /// the stripped inner. `@grounded_pure` (slice 9) walks for
    /// `UnwrapGrounded` to fail the moat.
    fn without_what_ends_here(&self, lowered: IrExpr) -> IrExpr {
        let (ty, span) = (lowered.ty.clone(), lowered.span);
        if self.grounded_coercion_sites.contains(&span) {
            let ty = match ty {
                Type::Grounded(inner) => *inner,
                other => other,
            };
            return IrExpr { kind: IrExprKind::UnwrapGrounded { value: Box::new(lowered) }, ty, span };
        }
        if self.confidence_dropped_sites.contains(&span) {
            return IrExpr { kind: IrExprKind::UnwrapGrounded { value: Box::new(lowered) }, ty, span };
        }
        lowered
    }

    /// Lower one replay arm. The body is lowered in the same
    /// per-arm scope the resolver opened (21-inv-E-2b), so any
    /// capture the arm binds is already reachable via
    /// `self.bindings` keyed by the capture's span.
    fn lower_replay_arm(&self, arm: &ReplayArm) -> IrReplayArm {
        let pattern = self.lower_replay_pattern(&arm.pattern);
        let capture = arm.capture.as_ref().map(|ident| IrReplayCapture {
            local_id: self.lookup_local(ident.span, "replay `as` capture"),
            name: ident.name.clone(),
            span: ident.span,
        });
        let body = Box::new(self.lower_expr(&arm.body));
        IrReplayArm {
            pattern,
            capture,
            body,
            span: arm.span,
        }
    }

    fn lower_replay_pattern(&self, pattern: &ReplayPattern) -> IrReplayPattern {
        match pattern {
            ReplayPattern::Llm { prompt, span } => IrReplayPattern::Llm {
                prompt: prompt.clone(),
                span: *span,
            },
            ReplayPattern::Tool { tool, arg, span } => IrReplayPattern::Tool {
                tool: tool.clone(),
                arg: self.lower_replay_tool_arg(arg),
                span: *span,
            },
            ReplayPattern::Approve { label, span } => IrReplayPattern::Approve {
                label: label.clone(),
                span: *span,
            },
        }
    }

    fn lower_replay_tool_arg(&self, arg: &ToolArgPattern) -> IrReplayToolArgPattern {
        match arg {
            ToolArgPattern::Wildcard { .. } => IrReplayToolArgPattern::Wildcard,
            ToolArgPattern::StringLit { value, .. } => {
                IrReplayToolArgPattern::StringLit(value.clone())
            }
            ToolArgPattern::Capture { name, span } => {
                IrReplayToolArgPattern::Capture(IrReplayCapture {
                    local_id: self.lookup_local(*span, "replay tool-arg capture"),
                    name: name.name.clone(),
                    span: *span,
                })
            }
        }
    }

    /// Resolve a capture ident's span to its `LocalId`. The
    /// resolver (E-2b) is the source of truth: every capture span
    /// is registered as `Binding::Local(_)` before the checker and
    /// lowerer ever see it. A missing binding here signals a
    /// resolver bug, not a user error, so we fall back to
    /// `LocalId(u32::MAX)` (the same sentinel `lower_ident` uses
    /// for unresolved names) so codegen doesn't panic — the
    /// resolver's diagnostics will already have been surfaced.
    fn lookup_local(&self, span: Span, context: &str) -> LocalId {
        match self.bindings.get(&span) {
            Some(Binding::Local(local_id)) => *local_id,
            _ => {
                let _ = context; // reserved for future debug-assert
                LocalId(u32::MAX)
            }
        }
    }

    /// Lower one `match` pattern (slice 45i). The resolver already
    /// disambiguated bare names (variant vs binding) via the
    /// bindings table.
    /// Each name an irrefutable destructuring `pattern` binds, with the
    /// field reads that take it out of a value of type `ty`, typed as the
    /// checker typed each read (`check_pattern` records a field pattern's
    /// read type at its span). `path` is the reads made so far.
    fn destructure_bindings(
        &self,
        pattern: &corvid_ast::Pattern,
        ty: &Type,
        path: &mut Vec<IrFieldRead>,
        out: &mut Vec<IrDestructureBinding>,
    ) {
        use corvid_ast::Pattern;
        let bind = |name: &corvid_ast::Ident, out: &mut Vec<IrDestructureBinding>, path: &[IrFieldRead]| {
            if let Some(Binding::Local(local_id)) = self.bindings.get(&name.span) {
                out.push(IrDestructureBinding { local_id: *local_id, name: name.name.clone(), ty: ty.clone(), path: path.to_vec() });
            }
        };
        match pattern {
            Pattern::Name { name, module: None, .. } => bind(name, out, path),
            Pattern::At { name, inner, .. } => {
                bind(name, out, path);
                self.destructure_bindings(inner, ty, path, out);
            }
            Pattern::Record { fields, .. } => {
                for field in fields {
                    let read_ty = self.remap_value_type(self.types.get(&field.span).cloned().unwrap_or(Type::Unknown));
                    path.push(IrFieldRead { field: field.name.name.clone(), ty: read_ty.clone() });
                    match &field.pattern {
                        Some(sub) => self.destructure_bindings(sub, &read_ty, path, out),
                        None => {
                            if let Some(Binding::Local(local_id)) = self.bindings.get(&field.name.span) {
                                out.push(IrDestructureBinding { local_id: *local_id, name: field.name.name.clone(), ty: read_ty.clone(), path: path.clone() });
                            }
                        }
                    }
                    path.pop();
                }
            }
            // `_` binds nothing; the checker refuses every other shape here.
            _ => {}
        }
    }

    fn lower_pattern(&self, pattern: &corvid_ast::Pattern) -> IrPattern {
        use corvid_ast::Pattern;
        match pattern {
            Pattern::Wildcard { .. } => IrPattern::Wildcard,
            // B06 — a number literal the checker typed `Decimal`, read
            // from its source digits by the parser the checker used, as a
            // literal expression is.
            Pattern::Literal { value, span } if matches!(self.types.get(span), Some(Type::Decimal)) => IrPattern::Literal(IrLiteral::Decimal(
                corvid_types::number_literal_text(value)
                    .and_then(|text| corvid_decimal::Decimal::parse(&text).ok())
                    // Unreachable for a program that checked.
                    .unwrap_or(corvid_decimal::Decimal::ZERO),
            )),
            Pattern::Literal { value, .. } => IrPattern::Literal(match value {
                corvid_ast::Literal::Int(v) => IrLiteral::Int(*v),
                corvid_ast::Literal::Float { value: v, .. } => IrLiteral::Float(*v),
                corvid_ast::Literal::String(s) => IrLiteral::String(s.clone()),
                corvid_ast::Literal::Bool(b) => IrLiteral::Bool(*b),
                corvid_ast::Literal::Nothing => IrLiteral::Nothing,
                // A duration literal the checker held to an exact value.
                corvid_ast::Literal::Duration { count, unit } => IrLiteral::Duration(
                    corvid_types::duration_literal_value(count, unit).unwrap_or(corvid_time::Duration::ZERO),
                ),
            }),
            Pattern::Name { name, module: Some(_), .. } => self.module_variant_pattern(name, Vec::new()),
            Pattern::Variant { name, module: Some(_), args, .. } => {
                self.module_variant_pattern(name, args.iter().map(|arg| self.lower_pattern(arg)).collect())
            }
            Pattern::Name { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Decl(def_id)) => {
                    let (owner, idx) = self.variant_owner(def_id);
                    IrPattern::Variant {
                        owner: owner,
                        variant_index: idx,
                        variant_name: name.name.clone(),
                        args: Vec::new(),
                    }
                }
                Some(Binding::BuiltIn(BuiltIn::FailureCase(kind))) => IrPattern::Variant {
                    owner: corvid_types::FAILURE_KIND_TYPE_ID,
                    variant_index: kind.index() as _,
                    variant_name: kind.name().to_string(),
                    args: Vec::new(),
                },
                Some(Binding::BuiltIn(b)) => match conflict_case(*b) {
                    Some(case) => conflict_pattern(case, Vec::new()),
                    None => IrPattern::None_,
                },
                Some(Binding::Local(local_id)) => IrPattern::Bind {
                    local_id: *local_id,
                    name: name.name.clone(),
                },
                None => IrPattern::Wildcard,
            },
            Pattern::At { name, inner, .. } => {
                let local_id = match self.bindings.get(&name.span) {
                    Some(Binding::Local(id)) => *id,
                    _ => LocalId(u32::MAX),
                };
                IrPattern::At {
                    local_id,
                    name: name.name.clone(),
                    inner: Box::new(self.lower_pattern(inner)),
                }
            }
            Pattern::Variant { name, args, .. } => {
                let lowered_args: Vec<IrPattern> =
                    args.iter().map(|a| self.lower_pattern(a)).collect();
                match self.bindings.get(&name.span) {
                    Some(Binding::Decl(def_id)) => {
                        let (owner, idx) = self.variant_owner(def_id);
                        IrPattern::Variant {
                            owner: owner,
                            variant_index: idx,
                            variant_name: name.name.clone(),
                            args: lowered_args,
                        }
                    }
                    Some(Binding::BuiltIn(b)) if conflict_case(*b).is_some() => {
                        conflict_pattern(conflict_case(*b).expect("a conflict case"), lowered_args)
                    }
                    Some(Binding::BuiltIn(b)) => {
                        let first = Box::new(
                            lowered_args.into_iter().next().unwrap_or(IrPattern::Wildcard),
                        );
                        match b {
                            BuiltIn::Some => IrPattern::Some_(first),
                            BuiltIn::Ok => IrPattern::Ok_(first),
                            BuiltIn::Err => IrPattern::Err_(first),
                            _ => IrPattern::Wildcard,
                        }
                    }
                    _ => IrPattern::Wildcard,
                }
            }
            Pattern::Record { fields, .. } => IrPattern::Record {
                fields: fields
                    .iter()
                    .map(|fp| {
                        let sub = match &fp.pattern {
                            Some(p) => self.lower_pattern(p),
                            None => match self.bindings.get(&fp.name.span) {
                                Some(Binding::Local(id)) => IrPattern::Bind {
                                    local_id: *id,
                                    name: fp.name.name.clone(),
                                },
                                _ => IrPattern::Wildcard,
                            },
                        };
                        (fp.name.name.clone(), sub)
                    })
                    .collect(),
            },
        }
    }

    fn lower_ident(&self, id: &Ident) -> IrExprKind {
        match self.bindings.get(&id.span) {
            Some(Binding::Local(local_id)) => IrExprKind::Local {
                local_id: *local_id,
                name: id.name.clone(),
            },
            // Bare unit variant (45h): `Pending` constructs the
            // zero-field variant value directly.
            Some(Binding::Decl(def_id))
                if self.symbols.get(*def_id).kind
                    == corvid_resolve::DeclKind::Variant =>
            {
                let (owner, idx) = self.variant_owner(def_id);
                IrExprKind::Call {
                    kind: IrCallKind::EnumConstructor {
                        def_id: owner,
                        variant_index: idx,
                    },
                    callee_name: id.name.clone(),
                    args: Vec::new(),
                }
            }
            Some(Binding::Decl(def_id)) => IrExprKind::Decl {
                def_id: self.remap_def_id(*def_id),
                name: id.name.clone(),
            },
            Some(Binding::BuiltIn(BuiltIn::None)) => IrExprKind::OptionNone,
            Some(Binding::BuiltIn(BuiltIn::Deleted)) => conflict_constructor(corvid_types::ConflictCase::Deleted, Vec::new()),
            Some(Binding::BuiltIn(_)) => IrExprKind::Local {
                local_id: LocalId(u32::MAX),
                name: id.name.clone(),
            },
            None => IrExprKind::Local {
                local_id: LocalId(u32::MAX),
                name: id.name.clone(),
            },
        }
    }

    fn python_member(&self, callee: &Expr) -> Option<&(DefId, String)> {
        let Expr::FieldAccess { target, field, .. } = callee else { return None };
        let Expr::Ident { name, .. } = target.as_ref() else { return None };
        let Binding::Decl(id) = self.bindings.get(&name.span)? else { return None };
        self.python_members.get(&(*id, field.name.clone()))
    }

    /// Whether the import declared at `span` imports a model file (B51).
    fn is_model_import(&self, span: Span) -> bool {
        self.file.decls.iter().any(|decl| {
            matches!(decl, corvid_ast::Decl::Import(import) if import.span == span && import.source == ImportSource::Model)
        })
    }

    /// `text_small.embed(text)` on a declared model (embeddings E1); the
    /// checker allowed it only on an embedding model.
    fn embed_call(&self, target: &Expr, field: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        let Expr::Ident { name, .. } = target else { return None };
        let Binding::Decl(id) = self.bindings.get(&name.span)? else { return None };
        if self.symbols.get(*id).kind != DeclKind::Model {
            return None;
        }
        // The checker allowed `transcribe` only on a model that
        // `transcribes: true` (AI breadth B1).
        if field.name == "transcribe" {
            return Some(IrExprKind::Call {
                kind: IrCallKind::TranscribeHosted { model: name.name.clone() },
                callee_name: format!("{}.transcribe", name.name),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            });
        }
        // The checker allowed `draw` only on a model that `draws:`.
        if field.name == "draw" {
            return Some(IrExprKind::Call {
                kind: IrCallKind::Draw { model: name.name.clone() },
                callee_name: format!("{}.draw", name.name),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            });
        }
        // The checker allowed `speak` only on a model that `speaks:`.
        if field.name == "speak" {
            return Some(IrExprKind::Call {
                kind: IrCallKind::Speak { model: name.name.clone() },
                callee_name: format!("{}.speak", name.name),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            });
        }
        if field.name != "embed" {
            return None;
        }
        Some(IrExprKind::Call {
            kind: IrCallKind::Embed { model: name.name.clone() },
            callee_name: format!("{}.embed", name.name),
            args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
        })
    }

    /// `tok.encode(text)`: an operation on an imported tokenizer (Native
    /// model inference N2), or `listen.transcribe(audio)` on a speech model.
    fn tokenizer_call(&self, target: &Expr, field: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        let Expr::Ident { name, .. } = target else { return None };
        let Binding::Decl(id) = self.bindings.get(&name.span)? else { return None };
        let entry = self.symbols.get(*id);
        if entry.kind != DeclKind::Import || !self.is_model_import(entry.span) {
            return None;
        }
        // `minilm.embed(text)` on an imported embedding model (embeddings
        // E5): the same call a declared model's `embed` is, named by the
        // import, one name across the program.
        if field.name == "embed" {
            return Some(IrExprKind::Call {
                kind: IrCallKind::Embed { model: name.name.clone() },
                callee_name: format!("{}.embed", name.name),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            });
        }
        // The checker allowed `rerank` only on a reranker (AI breadth B4).
        if field.name == "rerank" {
            return Some(IrExprKind::Call {
                kind: IrCallKind::Rerank { name: name.name.clone(), declared_in: self.current_module.map(|module| module.path.clone()) },
                callee_name: format!("{}.rerank", name.name),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            });
        }
        // The checker allowed `transcribe` only on a speech model.
        if field.name == "transcribe" {
            return Some(IrExprKind::Call {
                kind: IrCallKind::Transcribe { name: name.name.clone(), declared_in: self.current_module.map(|module| module.path.clone()) },
                callee_name: format!("{}.transcribe", name.name),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            });
        }
        let operation = corvid_models::TokenizerOperation::named(&field.name)?;
        Some(IrExprKind::Call {
            kind: IrCallKind::Tokenizer { name: name.name.clone(), operation, declared_in: self.current_module.map(|module| module.path.clone()) },
            callee_name: format!("{}.{}", name.name, field.name),
            args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
        })
    }

    fn lower_call(&self, callee: &Expr, args: &[Expr]) -> IrExprKind {
        // `target.method(args)` rewrites to a regular call
        // with the receiver prepended. Method DefId comes from the
        // resolver's per-type method side-table; the caller's type
        // is read from the type checker's per-expression side table.
        if let Expr::Call { .. } = callee {
            // (no-op: shouldn't happen — Call's callee is an Expr,
            // never another Call directly. Keeps the match arm
            // catchall narrower below.)
        }
        if let Expr::FieldAccess { target, field, .. } = callee {
            if let Some((def_id, callee_name)) = self.python_member(callee) {
                return IrExprKind::Call {
                    kind: IrCallKind::Tool { def_id: *def_id, effect: Effect::Safe },
                    callee_name: callee_name.clone(),
                    args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
                };
            }
            if let Some(rewrite) = self.embed_call(target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.tokenizer_call(target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_rule_check_call(field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_table_query(callee, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_table_call(callee, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_builtin_type_method_call(target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_type_method_call(target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_imported_call(callee, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_grounded_builtin_call(target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = stream::try_stream_builtin_call(self, target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_builtin_method_call(target, field, args) {
                return rewrite;
            }
            if let Some(rewrite) = self.try_method_call(target, field, args) {
                return rewrite;
            }
        }

        let (kind, callee_name) = match callee {
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::BuiltIn(BuiltIn::Ok)) => {
                    let inner = args
                        .first()
                        .map(|arg| self.lower_expr(arg))
                        .unwrap_or_else(|| IrExpr {
                            kind: IrExprKind::OptionNone,
                            ty: Type::Unknown,
                            span: name.span,
                        });
                    return IrExprKind::ResultOk {
                        inner: Box::new(inner),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::Err)) => {
                    let inner = args
                        .first()
                        .map(|arg| self.lower_expr(arg))
                        .unwrap_or_else(|| IrExpr {
                            kind: IrExprKind::OptionNone,
                            ty: Type::Unknown,
                            span: name.span,
                        });
                    return IrExprKind::ResultErr {
                        inner: Box::new(inner),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::Some)) => {
                    let inner = args
                        .first()
                        .map(|arg| self.lower_expr(arg))
                        .unwrap_or_else(|| IrExpr {
                            kind: IrExprKind::OptionNone,
                            ty: Type::Unknown,
                            span: name.span,
                        });
                    return IrExprKind::OptionSome {
                        inner: Box::new(inner),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::None)) => return IrExprKind::OptionNone,
                Some(Binding::BuiltIn(b @ (BuiltIn::Changed | BuiltIn::Taken))) => {
                    let case = conflict_case(*b).expect("a conflict case");
                    return conflict_constructor(case, args.iter().map(|arg| self.lower_expr(arg)).collect());
                }
                Some(Binding::BuiltIn(BuiltIn::Page)) => {
                    // `Page(items, next_cursor)` (slice 52c-2).
                    let mut lowered = args.iter().map(|a| self.lower_expr(a));
                    let items = lowered.next().unwrap_or_else(|| IrExpr {
                        kind: IrExprKind::List { items: vec![] },
                        ty: Type::Unknown,
                        span: name.span,
                    });
                    let next_cursor = lowered.next().unwrap_or_else(|| IrExpr {
                        kind: IrExprKind::OptionNone,
                        ty: Type::Option(Box::new(Type::String)),
                        span: name.span,
                    });
                    return IrExprKind::PageNew {
                        items: Box::new(items),
                        next_cursor: Box::new(next_cursor),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::LiveField)) => return self.lower_expr(&args[2]).kind,
                Some(Binding::BuiltIn(BuiltIn::LiveArguments)) => {
                    let items = args[2..].iter().map(|arg| {
                        let value = self.lower_expr(arg);
                        if value.ty != Type::Int { return value; }
                        IrExpr {
                            ty: Type::String, span: arg.span(),
                            kind: IrExprKind::BuiltinMethod {
                                kind: corvid_types::BuiltinMethodKind::IntToString,
                                receiver: Box::new(value), args: Vec::new(),
                            },
                        }
                    }).collect();
                    return IrExprKind::List { items };
                }
                Some(Binding::BuiltIn(BuiltIn::BrowserFieldKey | BuiltIn::BrowserRowKey)) if matches!(args.len(), 2 | 3) => {
                    return self.lower_expr(&args[1]).kind;
                }
                Some(Binding::BuiltIn(BuiltIn::BrowserFields)) if args.len() == 1 => {
                    return IrExprKind::BuiltinMethod {
                        kind: corvid_types::BuiltinMethodKind::BrowserFields,
                        receiver: Box::new(self.lower_expr(&args[0])),
                        args: Vec::new(),
                    };
                }
                // `form_for(move_card, ...)` and `button_for(archive_card,
                // ...)` (B10-2b-5): the action, named, renders a form that
                // posts to its path. The checker proved the name is an
                // action of this module.
                Some(Binding::BuiltIn(BuiltIn::FormFor | BuiltIn::ButtonFor))
                    if args.len() == 3 && self.action_named(&args[0]).is_some() =>
                {
                    let agent = self.action_named(&args[0]).expect("checked by the guard");
                    let path = format!("{}{}", corvid_types::action_input::ACTIONS_PATH, agent.name.name);
                    let receiver = IrExpr { kind: IrExprKind::Literal(IrLiteral::String(path.clone())), ty: Type::String, span: args[0].span() };
                    let mut lowered: Vec<IrExpr> = args[1..].iter().map(|arg| self.lower_expr(arg)).collect();
                    let is_button = matches!(self.bindings.get(&name.span), Some(Binding::BuiltIn(BuiltIn::ButtonFor)));
                    if is_button {
                        // A single-value input travels in a field named for
                        // the action's one input parameter; a whole-input
                        // record travels field by field ("").
                        let field = self.single_input_name(agent).unwrap_or_default();
                        lowered.push(IrExpr { kind: IrExprKind::Literal(IrLiteral::String(field)), ty: Type::String, span: name.span });
                    } else {
                        lowered.push(self.form_numbers.number(crate::IrFormTarget::Action(path), &args[2], name.span));
                    }
                    return IrExprKind::BuiltinMethod {
                        kind: if is_button {
                            corvid_types::BuiltinMethodKind::ActionButton
                        } else {
                            corvid_types::BuiltinMethodKind::ActionForm
                        },
                        receiver: Box::new(receiver),
                        args: lowered,
                    };
                }
                // `form_for(target, label)`: a blank form, drawn from the
                // input record the checker resolved for this call.
                Some(Binding::BuiltIn(BuiltIn::FormFor)) if args.len() == 2 && self.blank_forms.contains_key(&name.span) => {
                    // The record's id in the merged program, whichever
                    // module declared it and whichever module draws it.
                    let record = match self.remap_struct_type(self.blank_forms[&name.span].clone()) {
                        Type::Struct(id) => id,
                        Type::ImportedStruct(imported) => imported.def_id,
                        other => unreachable!("the checker records only a record for a blank form, not {other:?}"),
                    };
                    let record = IrExpr { kind: IrExprKind::Literal(IrLiteral::Int(i64::from(record.0))), ty: Type::Int, span: name.span };
                    let (kind, receiver, target) = match self.action_named(&args[0]) {
                        Some(agent) => {
                            let path = format!("{}{}", corvid_types::action_input::ACTIONS_PATH, agent.name.name);
                            let receiver = IrExpr { kind: IrExprKind::Literal(IrLiteral::String(path.clone())), ty: Type::String, span: args[0].span() };
                            (corvid_types::BuiltinMethodKind::BlankActionForm, receiver, Some(crate::IrFormTarget::Action(path)))
                        }
                        None => (corvid_types::BuiltinMethodKind::BlankRouteForm, self.lower_expr(&args[0]), route_form_target(&args[0])),
                    };
                    let mut lowered = vec![record, self.lower_expr(&args[1])];
                    lowered.extend(target.map(|target| self.form_numbers.number(target, &args[1], name.span)));
                    return IrExprKind::BuiltinMethod { kind, receiver: Box::new(receiver), args: lowered };
                }
                // `address_for(target, values)`: the checker proved the
                // route and that the values are its query.
                Some(Binding::BuiltIn(BuiltIn::AddressFor)) if !args.is_empty() => {
                    return IrExprKind::BuiltinMethod {
                        kind: corvid_types::BuiltinMethodKind::RouteAddress,
                        receiver: Box::new(self.lower_expr(&args[0])),
                        args: args[1..].iter().map(|arg| self.lower_expr(arg)).collect(),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::FormFor)) if args.len() == 3 => {
                    let mut lowered: Vec<IrExpr> = args[1..].iter().map(|arg| self.lower_expr(arg)).collect();
                    lowered.extend(route_form_target(&args[0]).map(|target| self.form_numbers.number(target, &args[2], name.span)));
                    return IrExprKind::BuiltinMethod {
                        kind: corvid_types::BuiltinMethodKind::RouteForm,
                        receiver: Box::new(self.lower_expr(&args[0])),
                        args: lowered,
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::Range)) => {
                    // range(start, end) rides the BuiltinMethod IR
                    // with `start` as the receiver.
                    let mut lowered = args.iter().map(|a| self.lower_expr(a));
                    let start = lowered.next().unwrap_or_else(|| IrExpr {
                        kind: IrExprKind::Literal(IrLiteral::Int(0)),
                        ty: Type::Int,
                        span: name.span,
                    });
                    let rest: Vec<IrExpr> = lowered.collect();
                    return IrExprKind::BuiltinMethod {
                        kind: corvid_types::BuiltinMethodKind::RangeIntList,
                        receiver: Box::new(start),
                        args: rest,
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::WeakNew)) => {
                    let strong =
                        args.first()
                            .map(|arg| self.lower_expr(arg))
                            .unwrap_or_else(|| IrExpr {
                                kind: IrExprKind::Literal(IrLiteral::Nothing),
                                ty: Type::Unknown,
                                span: name.span,
                            });
                    return IrExprKind::WeakNew {
                        strong: Box::new(strong),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::WeakUpgrade)) => {
                    let weak = args
                        .first()
                        .map(|arg| self.lower_expr(arg))
                        .unwrap_or_else(|| IrExpr {
                            kind: IrExprKind::Literal(IrLiteral::Nothing),
                            ty: Type::Unknown,
                            span: name.span,
                        });
                    return IrExprKind::WeakUpgrade {
                        weak: Box::new(weak),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::StreamMerge)) => {
                    return stream::lower_merge_call(self, name.span, args);
                }
                Some(Binding::BuiltIn(BuiltIn::StreamResumeToken)) => {
                    let stream =
                        args.first()
                            .map(|arg| self.lower_expr(arg))
                            .unwrap_or_else(|| IrExpr {
                                kind: IrExprKind::Literal(IrLiteral::Nothing),
                                ty: Type::Unknown,
                                span: name.span,
                            });
                    return IrExprKind::StreamResumeToken {
                        stream: Box::new(stream),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::Ask)) => {
                    let prompt =
                        args.first()
                            .map(|arg| self.lower_expr(arg))
                            .unwrap_or_else(|| IrExpr {
                                kind: IrExprKind::Literal(IrLiteral::String(String::new())),
                                ty: Type::String,
                                span: name.span,
                            });
                    return IrExprKind::Ask {
                        prompt: Box::new(prompt),
                        target_ty: args
                            .get(1)
                            .map(|arg| self.type_expr_to_type(arg))
                            .unwrap_or(Type::Unknown),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::Choose)) => {
                    let options =
                        args.first()
                            .map(|arg| self.lower_expr(arg))
                            .unwrap_or_else(|| IrExpr {
                                kind: IrExprKind::List { items: Vec::new() },
                                ty: Type::List(Box::new(Type::Unknown)),
                                span: name.span,
                            });
                    return IrExprKind::Choose {
                        options: Box::new(options),
                    };
                }
                Some(Binding::BuiltIn(BuiltIn::Resume)) => {
                    if let Some(Expr::Ident {
                        name: prompt_name, ..
                    }) = args.first()
                    {
                        if let Some(Binding::Decl(def_id)) = self.bindings.get(&prompt_name.span) {
                            if self.symbols.get(*def_id).kind == DeclKind::Prompt {
                                let token = args
                                    .get(1)
                                    .map(|arg| self.lower_expr(arg))
                                    .unwrap_or_else(|| IrExpr {
                                        kind: IrExprKind::Literal(IrLiteral::Nothing),
                                        ty: Type::Unknown,
                                        span: name.span,
                                    });
                                return IrExprKind::ResumeStream {
                                    prompt_def_id: self.remap_def_id(*def_id),
                                    prompt_name: prompt_name.name.clone(),
                                    token: Box::new(token),
                                };
                            }
                        }
                    }
                    (IrCallKind::Unknown, name.name.clone())
                }
                Some(Binding::Decl(def_id)) => {
                    let entry = self.symbols.get(*def_id);
                    if entry.kind == DeclKind::ImportedUse {
                        if let Some(rewrite) = self.try_imported_lifted_call(name, args) {
                            return rewrite;
                        }
                    }
                    let lowered_def_id = self.remap_def_id(*def_id);
                    let kind = match entry.kind {
                        DeclKind::Tool => {
                            // Effect is stored on the AST ToolDecl; we need
                            // it at call sites. We pass `Effect::Safe` as a
                            // stable default and let IrTool carry the truth.
                            // Codegen looks up the IrTool by def_id to route.
                            IrCallKind::Tool {
                                def_id: lowered_def_id,
                                effect: lookup_tool_effect(self.symbols, lowered_def_id),
                            }
                        }
                        DeclKind::Prompt => IrCallKind::Prompt {
                            route_arm: None,
                            adversarial_of: None,
                            def_id: lowered_def_id,
                        },
                        // A `fn` call (45r) lowers as an agent
                        // call: fns share the agent IR, so every
                        // tier's existing call path executes them.
                        DeclKind::Fn => IrCallKind::Agent {
                            def_id: lowered_def_id,
                        },
                        DeclKind::Agent => IrCallKind::Agent {
                            def_id: lowered_def_id,
                        },
                        DeclKind::Fixture => IrCallKind::Fixture {
                            def_id: lowered_def_id,
                        },
                        DeclKind::Type => IrCallKind::StructConstructor {
                            def_id: lowered_def_id,
                        },
                        DeclKind::Variant => {
                            let (owner, idx) = self.variant_owner(def_id);
                            IrCallKind::EnumConstructor {
                                def_id: owner,
                                variant_index: idx,
                            }
                        }
                        DeclKind::Import if self.is_model_import(entry.span) => {
                            IrCallKind::Model { name: name.name.clone(), declared_in: self.current_module.map(|module| module.path.clone()) }
                        }
                        _ => IrCallKind::Unknown,
                    };
                    (kind, name.name.clone())
                }
                Some(Binding::Local(local_id)) => (
                    IrCallKind::ClosureLocal {
                        local_id: *local_id,
                        signature: self.remap_value_type(self.types.get(&name.span).cloned().unwrap_or(Type::Unknown)),
                    },
                    name.name.clone(),
                ),
                _ => (IrCallKind::Unknown, name.name.clone()),
            },
            // Any other callee is a function value (`fs[0](x)`): it is
            // lowered as the first argument, then applied to the rest.
            other => {
                // The checker accepted the call, so the callee is a
                // function; an index or field read may carry no recorded
                // type, and the interpreter checks the value it applies.
                let callee = self.lower_expr(other);
                if !matches!(callee.ty, Type::Function { .. } | Type::Unknown) {
                    (IrCallKind::Unknown, "<indirect>".to_string())
                } else {
                    let signature = callee.ty.clone();
                    let mut lowered = vec![callee];
                    lowered.extend(args.iter().map(|a| self.lower_expr(a)));
                    return IrExprKind::Call { kind: IrCallKind::ClosureValue { signature }, callee_name: "<function value>".to_string(), args: lowered };
                }
            }
        };
        let mut lowered: Vec<IrExpr> = args.iter().map(|a| self.lower_expr(a)).collect();
        // A table row built without its trailing `revision` has never
        // been stored, so its revision is 0 (B09).
        if let (IrCallKind::StructConstructor { .. }, Expr::Ident { name, .. }) = (&kind, callee) {
            if self.table_named(name).is_some_and(|t| args.len() + 1 == t.record.fields.len()) {
                lowered.push(zero_revision(name.span));
            }
        }
        IrExprKind::Call { kind, callee_name, args: lowered }
    }

    /// The table a type name refers to, if it names one.
    fn table_named(&self, name: &Ident) -> Option<&'a corvid_ast::TableDecl> {
        let Some(Binding::Decl(id)) = self.bindings.get(&name.span) else { return None };
        corvid_types::table_decl(self.file, self.symbols.get(*id).span)
    }

    /// Detect and lower a `target.method(args)` call. Returns
    /// `Some(IrExprKind::Call { ... })` with the receiver prepended
    /// when `target`'s type matches a registered method. Returns
    /// `None` when the call doesn't resolve to a method (caller
    /// falls back to the regular field-access-of-a-fn path, which
    /// produces `IrCallKind::Unknown` and lets later validation error).
    fn try_method_call(&self, target: &Expr, field: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        // Receiver type lives on the type-checker's side-table.
        let recv_ty = self.types.get(&target.span())?;
        let recv_def_id = match recv_ty {
            Type::Struct(id) => *id,
            _ => return None,
        };
        let entry = self.methods.get(&recv_def_id)?.get(&field.name)?;
        let def_id = self.remap_def_id(entry.def_id);
        let kind = match entry.kind {
            corvid_resolve::resolver::MethodKind::Tool => IrCallKind::Tool {
                def_id,
                // Method-tool effects keep `Safe` as the conservative
                // default; the IR's `IrTool` carries the
                // declared effect once `define_tool` lowers it.
                effect: Effect::Safe,
            },
            corvid_resolve::resolver::MethodKind::Prompt => IrCallKind::Prompt { def_id, route_arm: None, adversarial_of: None },
            corvid_resolve::resolver::MethodKind::Agent => IrCallKind::Agent { def_id },
        };
        // Receiver becomes the first argument.
        let mut lowered_args: Vec<IrExpr> = Vec::with_capacity(args.len() + 1);
        lowered_args.push(self.lower_expr(target));
        lowered_args.extend(args.iter().map(|a| self.lower_expr(a)));
        Some(IrExprKind::Call {
            kind,
            callee_name: field.name.clone(),
            args: lowered_args,
        })
    }

    /// Builtin-method dispatch (slice 45c): re-derive the same
    /// lookup the checker performed from the receiver's checked
    /// type, and lower to `IrExprKind::BuiltinMethod` — the shared
    /// `corvid_types::builtin_method` table keeps the two in sync.
    fn try_builtin_method_call(
        &self,
        target: &Expr,
        field: &Ident,
        args: &[Expr],
    ) -> Option<IrExprKind> {
        let recv_ty = self.checked_types.get(&target.span())?;
        // The checker's own lookup, which looks through a grounded
        // receiver (grounded methods GM-1).
        let (sig, _) = corvid_types::builtin_method_on(recv_ty, &field.name)?;
        // B06 — `(a / b).round_<mode>(places)` on decimals is one
        // rounded division: the quotient never exists unrounded.
        if let (corvid_types::BuiltinMethodKind::DecimalRound(mode), Expr::BinOp { op: BinaryOp::Div, left, right, .. }) =
            (sig.kind, target)
        {
            return Some(IrExprKind::BuiltinMethod {
                kind: corvid_types::BuiltinMethodKind::DecimalDivideRound(mode),
                receiver: Box::new(self.lower_expr(left)),
                args: std::iter::once(self.lower_expr(right))
                    .chain(args.iter().map(|a| self.lower_expr(a)))
                    .collect(),
            });
        }
        // `value.ignoring_confidence()` is the written form of the
        // conversion lowering marks at a dropped site: one run-time form.
        if sig.kind == corvid_types::BuiltinMethodKind::IgnoreConfidence {
            return Some(IrExprKind::UnwrapGrounded { value: Box::new(self.lower_expr(target)) });
        }
        Some(IrExprKind::BuiltinMethod {
            kind: corvid_types::refine_builtin_method_kind(sig.kind, args),
            receiver: Box::new(self.lower_expr(target)),
            args: args.iter().map(|a| self.lower_expr(a)).collect(),
        })
    }

    /// `Shelf.save(row)`: a table operation (B09), recognized by the
    /// same `table_call_target` the checker uses.
    fn try_table_call(&self, callee: &Expr, args: &[Expr]) -> Option<IrExprKind> {
        let (table, op) = corvid_types::table_call_target(callee, self.file, self.symbols, self.bindings)?;
        Some(IrExprKind::TableOp {
            op,
            table: self.ir_table(table)?,
            args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
        })
    }

    /// A query chain (B09 P2), recognized and read by the same
    /// `table_ops` functions the checker uses.
    fn try_table_query(&self, callee: &Expr, args: &[Expr]) -> Option<IrExprKind> {
        let query = corvid_types::table_ops::table_query_call(callee, args, self.file, self.symbols, self.bindings)?;
        let filter = match query.filter {
            Some(Expr::Lambda { params, body, .. }) => {
                let row = &params.first()?.name.name;
                let condition = corvid_types::table_ops::query_condition(query.table, row, body).ok()?;
                Some(self.lower_table_filter(&condition, query.table))
            }
            Some(_) => return None,
            None => None,
        };
        let order = match query.order {
            Some(Expr::Lambda { params, body, .. }) => {
                Some(corvid_types::table_ops::query_column(query.table, &params.first()?.name.name, body)?)
            }
            Some(_) => return None,
            None => None,
        };
        let aggregate = match query.aggregate {
            None => None,
            Some((op, args)) => {
                use corvid_types::table_ops::QueryAggregate;
                // Each function reads one column, as the checker requires.
                let columns = args
                    .iter()
                    .map(|of| match of {
                        Expr::Lambda { params, body, .. } => {
                            let column = corvid_types::table_ops::query_column(query.table, &params.first()?.name.name, body)?;
                            let field = query.table.record.fields.iter().find(|f| f.name.name == column)?;
                            Some((column, self.type_ref_to_type(&field.ty)))
                        }
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                // `keys()` reads the table's one key column.
                let table_key = || {
                    let [key] = query.table.keys.as_slice() else { return None };
                    let field = query.table.record.fields.iter().find(|f| f.name.name == key.name)?;
                    Some((key.name.clone(), self.type_ref_to_type(&field.ty)))
                };
                let (key, value) = match (op, columns.as_slice()) {
                    (QueryAggregate::Keys | QueryAggregate::ByKey, []) => (None, Some(table_key()?)),
                    (QueryAggregate::CountBy, [key]) => (Some(key.clone()), None),
                    (QueryAggregate::SumBy, [key, value]) => (Some(key.clone()), Some(value.clone())),
                    (_, [value]) => (None, Some(value.clone())),
                    _ => (None, None),
                };
                Some(crate::types::IrQueryAggregate {
                    op,
                    column: value.as_ref().map(|(column, _)| column.clone()),
                    column_ty: value.map(|(_, ty)| ty),
                    key,
                })
            }
        };
        let nearest = match query.nearest {
            None => None,
            Some((Expr::Lambda { params, body, .. }, vector)) => Some(crate::types::IrNearest {
                column: corvid_types::table_ops::query_column(query.table, &params.first()?.name.name, body)?,
                query: Box::new(self.lower_expr(vector)),
            }),
            Some(_) => return None,
        };
        Some(IrExprKind::TableQuery {
            table: self.ir_table(query.table)?,
            filter,
            order,
            descending: query.descending,
            take: query.take.map(|count| Box::new(self.lower_expr(count))),
            aggregate,
            nearest,
        })
    }

    /// `Other.where(...).keys()` as an inner query of `outer`'s query
    /// (J3b), when `list` is one on a table in the same database. A table
    /// in another database is read first as a list instead (J3a), with
    /// the same result.
    fn keys_subquery(&self, list: &Expr, outer: &corvid_ast::TableDecl) -> Option<crate::types::IrSubquery> {
        let Expr::Call { callee, args, .. } = list else { return None };
        let query = corvid_types::table_ops::table_query_call(callee, args, self.file, self.symbols, self.bindings)?;
        if !matches!(query.aggregate, Some((corvid_types::table_ops::QueryAggregate::Keys, _))) || query.take.is_some() {
            return None;
        }
        if self.ir_table(query.table)?.database.name != self.ir_table(outer)?.database.name {
            return None;
        }
        let filter = match query.filter {
            Some(Expr::Lambda { params, body, .. }) => {
                let row = &params.first()?.name.name;
                let condition = corvid_types::table_ops::query_condition(query.table, row, body).ok()?;
                Some(self.lower_table_filter(&condition, query.table))
            }
            Some(_) => return None,
            None => None,
        };
        Some(crate::types::IrSubquery { table: self.ir_table(query.table)?, filter })
    }

    fn lower_table_filter(&self, condition: &corvid_types::table_ops::QueryCondition<'_>, table: &corvid_ast::TableDecl) -> crate::types::IrTableFilter {
        use corvid_types::table_ops::QueryCondition as C;
        use crate::types::IrTableFilter as F;
        match condition {
            C::Const(b) => F::Const(*b),
            C::Column(column) => F::Column(column.clone()),
            C::And(left, right) => F::And(Box::new(self.lower_table_filter(left, table)), Box::new(self.lower_table_filter(right, table))),
            C::Or(left, right) => F::Or(Box::new(self.lower_table_filter(left, table)), Box::new(self.lower_table_filter(right, table))),
            C::Not(inner) => F::Not(Box::new(self.lower_table_filter(inner, table))),
            C::InList { column, values } => match self.keys_subquery(values, table) {
                Some(inner) => F::InQuery { column: column.clone(), inner: Box::new(inner) },
                None => F::InList { column: column.clone(), values: Box::new(self.lower_expr(values)) },
            },
            C::Compare { column, op, value } => {
                F::Compare { column: column.clone(), op: *op, value: Box::new(self.lower_expr(value)) }
            }
            C::Text { column, test, value } => {
                F::Text { column: column.clone(), test: *test, value: Box::new(self.lower_expr(value)) }
            }
        }
    }

    /// A variant's sum type in the merged IR, and the variant's index. The
    /// type is one of this file's, or one the file imports with `use`,
    /// whose variants come with it: that one is found through the file's
    /// own imports and the id the merged IR gave the declaring module's
    /// type. Every tier builds and matches a variant by this pair.
    fn variant_owner(&self, variant: &DefId) -> (DefId, u32) {
        if let Some((owner, index)) = self.variant_owners.get(variant).copied() {
            return (self.remap_def_id(owner), index);
        }
        let merged = self.imported_variants.get(variant).and_then(|imported| {
            let target = match self.current_module {
                Some(module) => module.imports.uses.get(&imported.type_name),
                None => self.module_resolution.and_then(|modules| modules.lookup_imported_use(&imported.type_name)),
            }?;
            let key = ImportedDefKey { module_path: target.module_path.to_string_lossy().into_owned(), def_id: target.export.def_id };
            Some((*self.imported_def_ids.get(&key)?, imported.index))
        });
        merged.unwrap_or((corvid_types::UNRESOLVED_DEF_ID, 0))
    }

    /// The database a table of this module lives in, following an `in`
    /// that names a database imported from another module (B09 P11).
    fn table_database(&self, table: &str) -> Option<&'a corvid_ast::DatabaseDecl> {
        let (modules, current) = (self.module_resolution, self.current_module);
        let imported = |database: &str| modules.and_then(|m| corvid_types::table_ops::imported_database(m, current, database));
        corvid_types::table_ops::table_database_with(self.file, table, &imported)
    }

    /// What a table's operations need: its row type, key, columns and database.
    fn ir_table(&self, table: &corvid_ast::TableDecl) -> Option<crate::types::IrTable> {
        let def_id = self.remap_def_id(self.symbols.lookup_def(&table.name().name)?);
        let database = self.table_database(&table.name().name)?;
        Some(crate::types::IrTable {
            def_id,
            name: table.name().name.clone(),
            keys: table.keys.iter().map(|key| key.name.clone()).collect(),
            columns: table.record.fields.iter().map(|f| f.name.name.clone()).collect(),
            unique: table.unique.iter().map(|rule| rule.iter().map(|c| c.name.clone()).collect()).collect(),
            database: ir_database(database)?,
            grounded: table.grounded,
        })
    }

    /// `Instant.from_epoch_milliseconds(n)`: a method of a compiler-known
    /// type name, found with the lookup the checker used. Its one
    /// argument becomes the receiver.
    fn try_builtin_type_method_call(&self, target: &Expr, field: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        let receiver = corvid_types::builtin_type_receiver(target, self.bindings)?;
        let sig = corvid_types::builtin_type_method(&receiver, &field.name)?;
        let (first, rest) = args.split_first()?;
        Some(IrExprKind::BuiltinMethod {
            kind: sig.kind,
            receiver: Box::new(self.lower_expr(first)),
            args: rest.iter().map(|a| self.lower_expr(a)).collect(),
        })
    }

    /// `Person.name.check(value)`: a field's rule, asked through its type
    /// (`docs/proposals/ask-a-rule-before-storing.md`). The checker
    /// resolved the field and recorded it where `check` is written; the
    /// value becomes the receiver, and the two arguments name the field:
    /// the declaring type's id in the merged program, and the field's
    /// name.
    fn try_rule_check_call(&self, method: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        let (owner, field) = self.rule_checks.get(&method.span)?;
        let [value] = args else { return None };
        let owner = match self.remap_struct_type(owner.clone()) {
            Type::Struct(id) => id,
            Type::ImportedStruct(imported) => imported.def_id,
            _ => return None,
        };
        let literal = |literal: IrLiteral, ty: Type| IrExpr { kind: IrExprKind::Literal(literal), ty, span: method.span };
        Some(IrExprKind::BuiltinMethod {
            kind: corvid_types::BuiltinMethodKind::RuleCheck,
            receiver: Box::new(self.lower_expr(value)),
            args: vec![literal(IrLiteral::Int(i64::from(owner.0)), Type::Int), literal(IrLiteral::String(field.clone()), Type::String)],
        })
    }

    /// `Order.from_json(text)`: a method called on a type. The text
    /// becomes the receiver, and the target type travels in the call's
    /// checked `Result<T, JsonError>` type.
    fn try_type_method_call(
        &self,
        target: &Expr,
        field: &Ident,
        args: &[Expr],
    ) -> Option<IrExprKind> {
        // The checker decided the receiver names a type with this same
        // function, so the two layers cannot disagree.
        corvid_types::type_receiver(target, self.bindings, self.symbols, self.module_resolution)?;
        if args.len() != 1 {
            return None;
        }
        let sig = corvid_types::type_method(&Type::Unknown, &field.name)?;
        Some(IrExprKind::BuiltinMethod {
            kind: sig.kind,
            receiver: Box::new(self.lower_expr(&args[0])),
            args: Vec::new(),
        })
    }

    fn try_grounded_builtin_call(
        &self,
        target: &Expr,
        field: &Ident,
        args: &[Expr],
    ) -> Option<IrExprKind> {
        if field.name != "unwrap_discarding_sources" || !args.is_empty() {
            return None;
        }
        match self.types.get(&target.span())? {
            Type::Grounded(_) => Some(IrExprKind::UnwrapGrounded {
                value: Box::new(self.lower_expr(target)),
            }),
            _ => None,
        }
    }

    fn lower_test(&self, t: &TestDecl) -> IrTest {
        let id = self
            .symbols
            .lookup_def(&t.name.name)
            .unwrap_or(corvid_types::UNRESOLVED_DEF_ID);
        IrTest {
            id,
            name: t.name.name.clone(),
            trace_fixture: t.trace_fixture.clone(),
            approvals: t.approvals,
            caller: t.caller.as_ref().map(|caller| self.lower_test_caller(caller, t.span)),
            body: self.lower_block(&t.body),
            assertions: t
                .assertions
                .iter()
                .map(|assertion| self.lower_eval_assert(assertion))
                .collect(),
            span: t.span,
        }
    }

    /// A test's `caller:` line, with the program's role map and the
    /// test's own direct calls to actions, as the checker recorded them.
    fn lower_test_caller(&self, caller: &corvid_ast::TestCaller, test: Span) -> IrTestCaller {
        let who = match &caller.who {
            corvid_ast::TestCallerWho::SignedOut => IrTestCallerWho::SignedOut,
            corvid_ast::TestCallerWho::Person(person) => IrTestCallerWho::Person {
                id: person.id.clone(),
                display_name: person.display_name.clone(),
                permissions: person.permissions.clone(),
                roles: person.roles.iter().map(|role| role.name.clone()).collect(),
                tenant: person.tenant.clone(),
            },
        };
        let role_permissions = self
            .file
            .decls
            .iter()
            .find_map(|decl| match decl {
                Decl::Identity(identity) => Some(identity.role_permissions()),
                _ => None,
            })
            .unwrap_or_default();
        let calls = self
            .test_caller_calls
            .iter()
            .filter(|call| test.start <= call.start && call.end <= test.end)
            .copied()
            .collect();
        IrTestCaller { who, role_permissions, calls }
    }

    fn lower_fixture(&self, f: &FixtureDecl) -> IrFixture {
        let id = self
            .symbols
            .lookup_def(&f.name.name)
            .unwrap_or(corvid_types::UNRESOLVED_DEF_ID);
        IrFixture {
            id,
            name: f.name.name.clone(),
            params: self.lower_params(&f.params),
            return_ty: self.type_ref_to_type(&f.return_ty),
            body: self.lower_block(&f.body),
            span: f.span,
        }
    }

    fn lower_mock(&self, m: &MockDecl) -> IrMock {
        // A mock of an imported tool or prompt, by `use` or through a
        // module imported whole (`mock ai.lookup`), stands in for the
        // declaration in its own module, by the id the merged program
        // gave it, so every call to it meets the mock. The checker records
        // both spellings the same way, and the name kept is the
        // declaration's, so the IR does not depend on which was written.
        let target_id = match (self.imported_calls.get(&m.target.span), self.bindings.get(&m.target.span)) {
            (Some(imported), _) => self.remap_imported_target(imported),
            (None, Some(Binding::Decl(def_id))) => self.remap_def_id(*def_id),
            _ => corvid_types::UNRESOLVED_DEF_ID,
        };
        IrMock {
            target_id,
            target_name: m.target.name.clone(),
            params: self.lower_params(&m.params),
            return_ty: self.type_ref_to_type(&m.return_ty),
            body: self.lower_block(&m.body),
            span: m.span,
        }
    }

    /// The sum type and variant index the checker recorded at `span`
    /// for a variant written through a module: `lib.Red`.
    fn module_variant(&self, span: &Span) -> Option<(DefId, u32)> {
        let target = self.imported_calls.get(span)?;
        match target.kind {
            ImportedCallKind::Variant { index } => Some((self.remap_imported_target(target), index)),
            _ => None,
        }
    }

    /// `lib.Red` or `lib.Shade(n)` as a pattern. Both tiers match it by
    /// the declaring type's merged id and the variant's index, as they
    /// match a variant of this file.
    fn module_variant_pattern(&self, name: &Ident, args: Vec<IrPattern>) -> IrPattern {
        match self.module_variant(&name.span) {
            Some((owner, variant_index)) => IrPattern::Variant { owner, variant_index, variant_name: name.name.clone(), args },
            // Unreachable for a program that checked.
            None => IrPattern::Wildcard,
        }
    }

    fn try_imported_call(&self, callee: &Expr, field: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        let target = self.imported_calls.get(&callee.span())?;
        let def_id = self.remap_imported_target(target);
        let kind = match target.kind {
            ImportedCallKind::Type => IrCallKind::StructConstructor { def_id },
            ImportedCallKind::Variant { index } => IrCallKind::EnumConstructor { def_id, variant_index: index },
            ImportedCallKind::Tool => IrCallKind::Tool {
                def_id,
                effect: Effect::Safe,
            },
            ImportedCallKind::Prompt => IrCallKind::Prompt { def_id, route_arm: None, adversarial_of: None },
            ImportedCallKind::Agent => IrCallKind::Agent { def_id },
        };
        Some(IrExprKind::Call {
            kind,
            callee_name: target.name.clone(),
            args: if let Some(html) = self.stream_views.get(&callee.span()) {
                vec![IrExpr { kind: IrExprKind::Literal(IrLiteral::String(html.clone())), ty: Type::String, span: field.span }]
            } else {
                args.iter().map(|arg| self.lower_expr(arg)).collect()
            },
        })
    }

    fn type_expr_to_type(&self, expr: &Expr) -> Type {
        let Expr::Ident { name, .. } = expr else {
            return Type::Unknown;
        };
        match self.bindings.get(&name.span) {
            Some(Binding::BuiltIn(BuiltIn::Int)) => Type::Int,
            Some(Binding::BuiltIn(BuiltIn::Float)) => Type::Float,
            Some(Binding::BuiltIn(BuiltIn::Decimal)) => Type::Decimal,
            Some(Binding::BuiltIn(BuiltIn::Duration)) => Type::Duration,
            Some(Binding::BuiltIn(BuiltIn::Instant)) => Type::Instant,
            Some(Binding::BuiltIn(BuiltIn::TimeZone)) => Type::TimeZone,
            Some(Binding::BuiltIn(BuiltIn::ZonedTime)) => Type::ZonedTime,
            Some(Binding::BuiltIn(BuiltIn::Currency)) => Type::Currency,
            Some(Binding::BuiltIn(BuiltIn::Locale)) => Type::Locale,
            Some(Binding::BuiltIn(BuiltIn::Bytes)) => Type::Bytes,
            Some(Binding::BuiltIn(BuiltIn::Secret)) => Type::Secret,
            Some(Binding::BuiltIn(BuiltIn::String)) => Type::String,
            Some(Binding::BuiltIn(BuiltIn::Bool)) => Type::Bool,
            Some(Binding::BuiltIn(BuiltIn::Nothing)) => Type::Nothing,
            Some(Binding::Decl(def_id)) => Type::Struct(self.remap_def_id(*def_id)),
            _ => Type::Unknown,
        }
    }

    fn try_imported_lifted_call(&self, name: &Ident, args: &[Expr]) -> Option<IrExprKind> {
        let target = self.imported_calls.get(&name.span)?;
        let def_id = self.remap_imported_target(target);
        let kind = match target.kind {
            ImportedCallKind::Type => IrCallKind::StructConstructor { def_id },
            ImportedCallKind::Variant { index } => IrCallKind::EnumConstructor { def_id, variant_index: index },
            ImportedCallKind::Tool => IrCallKind::Tool {
                def_id,
                effect: Effect::Safe,
            },
            ImportedCallKind::Prompt => IrCallKind::Prompt { def_id, route_arm: None, adversarial_of: None },
            ImportedCallKind::Agent => IrCallKind::Agent { def_id },
        };
        Some(IrExprKind::Call {
            kind,
            callee_name: target.name.clone(),
            args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
        })
    }

    /// The type a type reference stands for, as the checker resolved
    /// it, with ids remapped into the merged IR. The checker records
    /// every reference lowering reads (`checker/signature_types.rs`),
    /// so a missing entry is a compiler bug, not a user error.
    fn type_ref_to_type(&self, tr: &TypeRef) -> Type {
        let Some(ty) = self.type_refs.get(&tr.span()) else {
            panic!(
                "internal compiler error: the type checker did not record the type reference at {:?}; \
                 add its position to `record_signature_types`",
                tr.span()
            );
        };
        self.remap_struct_type_deep(ty.clone())
    }

    /// [`Self::type_ref_to_type`] for a declared type whose JSON form
    /// carries a confidence: `Uncertain<T>` stays `Uncertain<T>`.
    fn type_ref_keeping_confidence(&self, tr: &TypeRef) -> Type {
        self.keep_uncertain.set(true);
        let ty = self.type_ref_to_type(tr);
        self.keep_uncertain.set(false);
        ty
    }
}
/// Extract the `Upload<Format>` format tag (`Csv`, `Pdf`, …) from a
/// route body type ref (slice 52c-2). Returns `None` for any other
/// body type. The resolved `Type::Upload` loses the tag because the
/// format name is not a declared type, so serve reads it from here.
fn upload_format_tag(ty: &TypeRef) -> Option<String> {
    match ty {
        TypeRef::Generic { name, args, .. } if name.name == "Upload" && args.len() == 1 => {
            match &args[0] {
                TypeRef::Named { name, .. } => Some(name.name.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Lower a connector's `auth:` clause (slice 52g-3). Only the secret
/// reference NAMES are carried — never a literal value — so a trace can
/// name which secret was used without ever revealing it.
pub fn lower_connector_auth(auth: &ConnectorAuth) -> IrConnectorAuth {
    match auth {
        ConnectorAuth::Bearer(secret) => IrConnectorAuth::Bearer {
            secret: secret.name.clone(),
        },
        ConnectorAuth::Header { name, value } => IrConnectorAuth::Header {
            name: name.clone(),
            secret: value.name.clone(),
        },
        ConnectorAuth::Basic { username, password } => IrConnectorAuth::Basic {
            username_secret: username.name.clone(),
            password_secret: password.name.clone(),
        },
    }
}

/// A composed profile's worst-case cost, exact (exact money XM-1).
fn cost_profile_dimension(profile: &corvid_types::effects::ComposedProfile) -> corvid_decimal::Decimal {
    match profile.dimensions.get("cost") {
        Some(corvid_ast::DimensionValue::Cost(value)) => *value,
        _ => corvid_decimal::Decimal::ZERO,
    }
}

fn confidence_profile_dimension(profile: &corvid_types::effects::ComposedProfile) -> f64 {
    match profile.dimensions.get("confidence") {
        Some(corvid_ast::DimensionValue::Number(value)) => *value,
        _ => 1.0,
    }
}

/// A composed effect profile is reversible unless it carries an explicit
/// `reversible: false` (slice 52d-1). Effects default to reversible; the
/// `LeastReversible` composition rule inserts `Bool(false)` the moment
/// any composed effect is irreversible.
fn profile_is_reversible(profile: &corvid_types::effects::ComposedProfile) -> bool {
    !matches!(
        profile.dimensions.get("reversible"),
        Some(corvid_ast::DimensionValue::Bool(false))
    )
}

fn agent_cost_budget(agent: &AgentDecl) -> Option<corvid_decimal::Decimal> {
    agent
        .constraints
        .iter()
        .filter(|constraint| canonical_dimension_name(&constraint.dimension.name) == "cost")
        .filter_map(numeric_constraint_value)
        .min()
}

/// The checker's expression types with every `Uncertain<T>` read as its
/// `T`; borrowed as they are when no type mentions one, which is every
/// file that calls no prompt.
fn types_without_uncertain(types: &HashMap<Span, Type>) -> std::borrow::Cow<'_, HashMap<Span, Type>> {
    let uncertain = |ty: &Type| ty.mentions(&|part| matches!(part, Type::Uncertain(_)));
    if !types.values().any(uncertain) {
        return std::borrow::Cow::Borrowed(types);
    }
    std::borrow::Cow::Owned(types.iter().map(|(span, ty)| (*span, ty.clone().without_uncertain())).collect())
}

fn is_wrapping_int_binop(op: BinaryOp, ty: Option<&Type>) -> bool {
    // See through `Grounded<>`: a grounded `Int` operator under a
    // `@wrapping` agent must lower to the wrapping path, not the
    // overflow-trapping one — `Grounded<Int>` is operationally an
    // `Int` (Provenance Propagation, native value-correctness).
    matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul)
        && matches!(ty.map(Type::ungrounded), Some(Type::Int))
}

fn is_wrapping_int_unop(op: UnaryOp, ty: Option<&Type>) -> bool {
    matches!(op, UnaryOp::Neg) && matches!(ty.map(Type::ungrounded), Some(Type::Int))
}

/// Retrieve a tool's declared effect by its `DefId`.
///
/// Note: the `SymbolTable` only stores `DeclEntry`, not the full decl.
/// We don't have access to the AST here without plumbing it in, so we
/// conservatively return `Safe`. The IR also records effect on `IrTool`
/// itself, so codegen should prefer that. A refactor to flow effects
/// through the symbol table can happen when it becomes a hot path.
fn lookup_tool_effect(_symbols: &SymbolTable, _def_id: DefId) -> Effect {
    Effect::Safe
}


/// The 46c history-recognition rule, applied syntactically: a
/// parameter typed `List<AiMessage>`. Works across module
/// boundaries (the std/ai import) without def-id gymnastics; the
/// checker verifies the local shape and the VM validates values.
pub fn param_is_history(p: &Param) -> bool {
    matches!(&p.ty, corvid_ast::TypeRef::Generic { name, args, .. }
        if name.name == "List"
            && args.len() == 1
            && matches!(&args[0], corvid_ast::TypeRef::Named { name, .. } if name.name == "AiMessage"))
}

/// A `database` block as table operations and `atomic:` blocks run it.
/// A `database` block as table operations reach it. `None` when a
/// required setting is missing, which the checker has already reported.
pub fn ir_database(database: &corvid_ast::DatabaseDecl) -> Option<crate::types::IrDatabase> {
    Some(crate::types::IrDatabase {
        name: database.name.name.clone(),
        engine: database.engine.as_ref()?.name.clone(),
        location: database.location.clone()?,
        tls: database.tls.as_ref().map(|tls| tls.name.clone()),
        connections: database.connections.and_then(|(count, _)| u32::try_from(count).ok()),
        encryption_key_secret: database.encryption.as_ref().map(|encryption| encryption.secret.clone()),
        encryption_previous_secret: database.encryption.as_ref().and_then(|encryption| encryption.previous.clone()),
    })
}
