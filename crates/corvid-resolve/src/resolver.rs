//! Two-pass name resolver for Corvid.
//!
//! Pass 1: collect every top-level declaration into the file's symbol
//! table. Duplicates are reported and only the first wins.
//!
//! Pass 2: walk the AST and record a `Binding` for every identifier use.
//! Undefined names are reported; resolution continues.

mod arm_names;
mod braced_names;

pub use braced_names::{BracedName, BracedText};

use crate::errors::{ResolveError, ResolveErrorKind};
use crate::scope::{Binding, DefId, DeclKind, LocalId, LocalScope, SymbolTable};
use corvid_ast::{
    AgentDecl, Block, Decl, EvalAssert, EvalDecl, Expr, ExtendDecl, ExtendMethodKind, File,
    HttpRouteDecl, Ident, PromptDecl, ReplayArm, ReplayPattern, ServerDecl, Span, Stmt, TestDecl,
    ToolArgPattern, ToolDecl, TypeDecl, TypeRef, Visibility,
};
use std::collections::{HashMap, HashSet};

/// Output of name resolution. The AST itself is not mutated — bindings
/// live in a side table keyed by the span of each identifier use.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub symbols: SymbolTable,
    pub bindings: HashMap<Span, Binding>,
    pub errors: Vec<ResolveError>,
    /// Method side-table — per-receiver-type registry of
    /// methods declared in `extend T:` blocks. Outer key is the type's
    /// `DefId`; inner map is keyed by method name. Methods don't
    /// collide across types (`Point.distance` and `Line.distance`
    /// coexist) but must be unique within a single type.
    pub methods: HashMap<DefId, HashMap<String, MethodEntry>>,
    /// Replay-pattern side-table — for each `ReplayPattern` the
    /// resolver walked, either the `DefId` of the resolved
    /// prompt/tool or `Approve` for approval-label patterns. Keyed
    /// by the pattern's span so downstream passes (checker, IR)
    /// can look up the resolution without re-walking string
    /// literals. See [`ReplayPatternBinding`].
    pub replay_pattern_bindings: HashMap<Span, ReplayPatternBinding>,
    /// Sum-type side-table (slice 45h): variant `DefId` ->
    /// (owning type `DefId`, variant index). Populated during decl
    /// collection; the checker and lowerer use it to type/construct
    /// variant calls.
    pub variant_owners: HashMap<DefId, (DefId, u32)>,
    /// The variants this file has through a sum type it imports with
    /// `use`: variant `DefId` -> the type's name in this file and the
    /// variant's index. Such a variant is a `DeclKind::Variant` symbol
    /// with no entry in `variant_owners`, whose owner must be a
    /// declaration of this file.
    pub imported_variants: HashMap<DefId, ImportedVariantOwner>,
    /// Route-local side-table (slice 52a): the `LocalId`s the resolver
    /// binds for a server route's `path` / `query` / `body` / `actor`
    /// locals, keyed by the route's span. IR lowering reads this to
    /// build a synthetic per-route handler agent whose params reuse
    /// these ids, so `corvid serve` can execute ANY route body (path /
    /// query / typed body) through the ordinary agent machinery.
    pub route_locals: HashMap<Span, RouteLocals>,
    /// Every label this file asks an approval for: the name written after
    /// `approve`, wherever the statement is in an agent, a method or a
    /// route. The one list of what the file's `approve` lines name; an
    /// assertion about an approval is checked against it.
    pub approval_labels: HashSet<String>,
    /// Uses that only an import alias can make, whose alias nothing in
    /// the file declares: `other.Red`, `other.Shade(3)`, `other.LIMIT`
    /// (see [`crate::names_a_module_member`]) and `mock other.lookup`.
    /// Each is the alias and the span of the qualified name. The checker
    /// reports each once, as an import the file lacks; the resolver does
    /// not also call the alias an undefined name.
    pub aliases_declared_nowhere: Vec<(String, Span)>,
    /// Texts outside a prompt that hold a name of their body in braces,
    /// which nothing in the file fills (`braced_names.rs`).
    pub braced_texts: Vec<BracedText>,
}

/// A variant of a sum type a file imports with `use`, which the file's
/// own source does not declare. Whoever loads the modules reads these
/// from the declaring file and hands them to
/// [`resolve_with_imported_variants`]: importing a sum type brings its
/// variants with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedVariant {
    /// The type's name in the importing file (`use Color as Hue` is `Hue`).
    pub type_name: String,
    /// The variant's name, as its type declares it.
    pub variant: String,
    /// Its position among the type's variants.
    pub index: u32,
    /// The module the type comes from, as the `import` wrote it.
    pub module: String,
    /// The `use` item that brings the type in.
    pub span: Span,
}

/// Where an imported variant belongs: its type's name in this file, and
/// its position among the type's variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedVariantOwner {
    pub type_name: String,
    pub index: u32,
}

/// The `LocalId`s a route body binds for its request locals (slice
/// 52a). `path` is always present; the rest exist when the route
/// declares a query/body type or carries an auth policy.
#[derive(Debug, Clone, Copy)]
pub struct RouteLocals {
    pub path: LocalId,
    pub query: Option<LocalId>,
    pub body: Option<LocalId>,
    pub actor: Option<LocalId>,
}

/// Resolver-side handle for a replay pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayPatternBinding {
    /// `llm("<name>")` resolved to the prompt declaration with this `DefId`.
    Llm(DefId),
    /// `tool("<name>", ...)` resolved to the tool declaration with this `DefId`.
    Tool(DefId),
    /// `approve("<label>")` — labels have no `DefId`; the resolver
    /// only verifies the label is used somewhere in the file.
    Approve,
}

/// One method's resolution metadata. The actual method body lives in
/// the AST under `Decl::Extend(ext).methods[i]`; this entry is the
/// side-table indexable handle.
#[derive(Debug, Clone)]
pub struct MethodEntry {
    /// Fresh `DefId` allocated for this method. Distinct from any
    /// top-level decl's DefId because methods aren't in the file's
    /// by-name namespace (multiple types can share a method name).
    pub def_id: DefId,
    /// Tool / prompt / agent kind, mirroring the `ExtendMethodKind`
    /// at the AST level. Tells the typechecker which dispatch path
    /// to use when rewriting the call.
    pub kind: MethodKind,
    /// Visibility from the extend block. The current implementation stores it; later
    /// (package manager) gives it cross-file enforcement teeth.
    pub visibility: Visibility,
    /// Span of the declaration for diagnostics.
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodKind {
    Tool,
    Prompt,
    Agent,
}

pub fn resolve(file: &File) -> Resolved {
    resolve_with_imported_variants(file, &[])
}

/// The variants `file` has through the public sum types it imports with
/// `use`. `module_file` gives the parsed file an import names. Importing
/// a sum type brings its variants, since the type cannot be built or
/// matched without them; `use Color as Hue` renames the type only.
pub fn imported_variants(file: &File, module_file: &dyn Fn(&corvid_ast::ImportDecl) -> Option<File>) -> Vec<ImportedVariant> {
    let mut variants = Vec::new();
    let corvid_imports = file.decls.iter().filter_map(|decl| match decl {
        Decl::Import(import)
            if matches!(
                import.source,
                corvid_ast::ImportSource::Corvid | corvid_ast::ImportSource::RemoteCorvid | corvid_ast::ImportSource::PackageCorvid
            ) =>
        {
            Some(import)
        }
        _ => None,
    });
    for import in corvid_imports.filter(|import| !import.use_items.is_empty()) {
        let Some(module) = module_file(import) else { continue };
        for item in &import.use_items {
            let declared = module.decls.iter().find_map(|decl| match decl {
                Decl::Type(ty) if ty.name.name == item.name.name && ty.visibility.is_callable_from_outside_file() => Some(ty),
                _ => None,
            });
            let Some(ty) = declared else { continue };
            let type_name = item.alias.as_ref().unwrap_or(&item.name).name.clone();
            variants.extend(ty.variants.iter().enumerate().map(|(index, variant)| ImportedVariant {
                type_name: type_name.clone(),
                variant: variant.name.name.clone(),
                index: index as u32,
                module: import.module.clone(),
                span: item.span,
            }));
        }
    }
    variants
}

/// [`resolve`], with the variants of the sum types `file` imports with
/// `use` in scope as they are in the file that declares them.
pub fn resolve_with_imported_variants(file: &File, imported: &[ImportedVariant]) -> Resolved {
    let mut r = Resolver::new();
    r.collect_decls(file);
    r.declare_imported_variants(file, imported);
    r.collect_methods(file);
    r.collect_approval_labels(file);
    r.resolve_file(file);
    let braced_texts = std::mem::take(&mut r.braced_texts).unfilled(&r.bindings);
    Resolved {
        symbols: r.symbols,
        bindings: r.bindings,
        errors: r.errors,
        methods: r.methods,
        replay_pattern_bindings: r.replay_pattern_bindings,
        variant_owners: r.variant_owners,
        imported_variants: r.imported_variants,
        route_locals: r.route_locals,
        approval_labels: r.known_approval_labels,
        aliases_declared_nowhere: r.aliases_declared_nowhere,
        braced_texts,
    }
}

struct Resolver {
    symbols: SymbolTable,
    bindings: HashMap<Span, Binding>,
    errors: Vec<ResolveError>,
    /// One scope per enclosing function/agent/prompt/tool. v0.1 keeps it
    /// single-level inside a function body (Python-style: all block-local
    /// bindings share the function scope).
    scopes: Vec<LocalScope>,
    next_local_id: u32,
    /// Method side-table. Populated in `collect_methods` after
    /// `collect_decls` has run (so type DefIds are known before we look
    /// up `extend T:` targets).
    methods: HashMap<DefId, HashMap<String, MethodEntry>>,
    /// Replay-pattern side-table — populated as `resolve_expr` walks
    /// `Expr::Replay` blocks.
    replay_pattern_bindings: HashMap<Span, ReplayPatternBinding>,
    /// Set of approval labels that appear at `approve Label(...)`
    /// sites anywhere in the file. Populated by
    /// `collect_approval_labels` after `collect_decls` so
    /// `replay ... when approve("Label") -> ...` can be
    /// presence-checked without walking the file a second time.
    known_approval_labels: HashSet<String>,
    variant_owners: HashMap<DefId, (DefId, u32)>,
    imported_variants: HashMap<DefId, ImportedVariantOwner>,
    /// Route-local side-table (slice 52a). Populated in
    /// `resolve_http_route_decl`.
    route_locals: HashMap<Span, RouteLocals>,
    /// Whether the body being resolved is a route's. Only read to word
    /// the error for `actor` where nobody is signed in.
    in_route: bool,
    /// The names the route being resolved binds for what it reads from a
    /// request, each with what it is. Empty outside a route's body.
    route_values: Vec<(&'static str, String)>,
    /// The names in this route's address, each read as `path.<name>`.
    route_path_names: Vec<String>,
    aliases_declared_nowhere: Vec<(String, Span)>,
    braced_texts: braced_names::BracedTexts,
    /// Whether the pattern being resolved is a `match` arm's, whose names
    /// are the arm's own (`arm_names.rs`), and not a destructuring
    /// statement's, whose names are the body's.
    in_arm_pattern: bool,
    /// The names the arm pattern being resolved has bound so far.
    arm_pattern_names: Vec<(String, Span)>,
    /// The names of arms that have ended, for a read that comes too late.
    ended_arm_names: Vec<arm_names::EndedArmName>,
}

impl Resolver {
    fn new() -> Self {
        Self {
            symbols: SymbolTable::new(),
            bindings: HashMap::new(),
            errors: Vec::new(),
            scopes: Vec::new(),
            next_local_id: 0,
            methods: HashMap::new(),
            replay_pattern_bindings: HashMap::new(),
            known_approval_labels: HashSet::new(),
            variant_owners: HashMap::new(),
            imported_variants: HashMap::new(),
            route_locals: HashMap::new(),
            in_route: false,
            route_values: Vec::new(),
            route_path_names: Vec::new(),
            aliases_declared_nowhere: Vec::new(),
            braced_texts: Default::default(),
            in_arm_pattern: false,
            arm_pattern_names: Vec::new(),
            ended_arm_names: Vec::new(),
        }
    }

    /// Declares each variant an imported sum type brings. A name this
    /// file already has, by its own declaration or through another
    /// imported type, is an error at the `use` that names both sides:
    /// which `Red` a bare `Red` meant would otherwise depend on order.
    fn declare_imported_variants(&mut self, file: &File, imported: &[ImportedVariant]) {
        for variant in imported {
            // `use Fail, Down`, where `Down` is a variant of `Fail`: the two
            // names are one, which the checker says at the name to take out
            // (`ImportedNameIsAVariant`).
            let named_beside_its_type = file.decls.iter().any(|decl| match decl {
                Decl::Import(import) => {
                    import.use_items.iter().any(|item| item.span == variant.span)
                        && import.use_items.iter().any(|item| item.alias.is_none() && item.name.name == variant.variant)
                }
                _ => false,
            });
            if named_beside_its_type {
                continue;
            }
            match self.symbols.declare(&variant.variant, DeclKind::Variant, variant.span) {
                Ok(id) => {
                    self.imported_variants
                        .insert(id, ImportedVariantOwner { type_name: variant.type_name.clone(), index: variant.index });
                }
                Err(_) => {
                    let other = self
                        .symbols
                        .lookup_def(&variant.variant)
                        .and_then(|id| self.imported_variants.get(&id))
                        .map(|owner| format!("a variant of the imported type `{}`", owner.type_name))
                        .unwrap_or_else(|| "declared in this file".to_string());
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::ImportedVariantClash {
                            variant: variant.variant.clone(),
                            type_name: variant.type_name.clone(),
                            module: variant.module.clone(),
                            other,
                        },
                        span: variant.span,
                    });
                }
            }
        }
    }

    // ---------------- pass 1 ----------------

    fn collect_decls(&mut self, file: &File) {
        for decl in &file.decls {
            let (name, kind, span) = match decl {
                Decl::Import(i) => {
                    // An `import ... as alias` binds `alias`. Without an alias,
                    // we use the module name as the binding name (rough but
                    // serviceable for v0.1).
                    let name = i
                        .alias
                        .as_ref()
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| i.module.clone());
                    if let Err(first_span) = self.symbols.declare(&name, DeclKind::Import, i.span) {
                        self.duplicate_decl(name, DeclKind::Import, i.span, first_span);
                    }
                    for function in &i.python_functions {
                        let id = self.symbols.allocate_def(&function.name.name, DeclKind::Tool, function.name.span);
                        self.bindings.insert(function.name.span, Binding::Decl(id));
                    }
                    for item in &i.use_items {
                        let lifted = item
                            .alias
                            .as_ref()
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| item.name.name.clone());
                        if let Err(first_span) =
                            self.symbols.declare(&lifted, DeclKind::ImportedUse, item.span)
                        {
                            self.duplicate_decl(lifted, DeclKind::ImportedUse, item.span, first_span);
                        }
                    }
                    continue;
                }
                Decl::Type(t) => {
                    if t.variants.is_empty() {
                        (t.name.name.clone(), DeclKind::Type, t.span)
                    } else {
                        // Sum type (45h): declare the type, then each
                        // variant as a file-scope constructor.
                        // Duplicate variant names (across any decls)
                        // surface as ordinary duplicate-decl errors.
                        let owner_id = match self
                            .symbols
                            .declare(&t.name.name, DeclKind::Type, t.span)
                        {
                            Ok(id) => id,
                            Err(first_span) => {
                                self.duplicate_decl(t.name.name.clone(), DeclKind::Type, t.span, first_span);
                                continue;
                            }
                        };
                        for (idx, variant) in t.variants.iter().enumerate() {
                            match self.symbols.declare(
                                &variant.name.name,
                                DeclKind::Variant,
                                variant.span,
                            ) {
                                Ok(vid) => {
                                    self.variant_owners.insert(vid, (owner_id, idx as u32));
                                }
                                Err(first_span) => {
                                    self.duplicate_decl(variant.name.name.clone(), DeclKind::Variant, variant.span, first_span);
                                }
                            }
                        }
                        continue;
                    }
                }
                Decl::Store(s) => (s.name.name.clone(), DeclKind::Store, s.span),
                // A table is a record type; the checker knows it is stored.
                Decl::Table(t) => (t.record.name.name.clone(), DeclKind::Type, t.record.span),
                Decl::Database(d) => (d.name.name.clone(), DeclKind::Database, d.span),
                Decl::Tool(t) => (t.name.name.clone(), DeclKind::Tool, t.span),
                Decl::Prompt(p) => (p.name.name.clone(), DeclKind::Prompt, p.span),
                Decl::Agent(a) => (a.name.name.clone(), DeclKind::Agent, a.span),
                Decl::Fn(f) => (f.name.name.clone(), DeclKind::Fn, f.span),
                Decl::Eval(e) => (e.name.name.clone(), DeclKind::Eval, e.span),
                Decl::Test(t) => (t.name.name.clone(), DeclKind::Test, t.span),
                Decl::Fixture(f) => (f.name.name.clone(), DeclKind::Fixture, f.span),
                Decl::Mock(_) => {
                    // Mocks override existing tool names during test execution.
                    // They intentionally do not declare a top-level callable
                    // with the same name as the tool they replace.
                    continue;
                }
                Decl::Effect(e) => (e.name.name.clone(), DeclKind::Effect, e.span),
                Decl::Model(m) => (m.name.name.clone(), DeclKind::Model, m.span),
                Decl::Server(s) => (s.name.name.clone(), DeclKind::Server, s.span),
                Decl::Identity(i) => (i.name.name.clone(), DeclKind::Identity, i.span),
                Decl::Schedule(_) => {
                    continue;
                }
                Decl::Traces(_) => {
                    continue;
                }
                Decl::Connector(c) => {
                    // 52g-3: each `operation` becomes a callable tool
                    // symbol, so an agent can call it by name. The
                    // connector name itself is not a callable symbol.
                    for op in &c.operations {
                        if let Err(first_span) =
                            self.symbols.declare(&op.name.name, DeclKind::Tool, op.span)
                        {
                            self.duplicate_decl(op.name.name.clone(), DeclKind::Tool, op.span, first_span);
                        }
                    }
                    continue;
                }
                Decl::Extend(_) => {
                    // The parser accepts `extend T:`
                    // blocks; method registration into a per-type
                    // method table lands in the next step. For now the
                    // extend decl contributes no top-level symbols
                    // (methods are scoped to the receiver type, not
                    // to the file's symbol namespace).
                    continue;
                }
            };
            if let Err(first_span) = self.symbols.declare(&name, kind, span) {
                self.duplicate_decl(name, kind, span, first_span);
            }
        }
    }

    /// Records that `name`, declared as a `kind` at `span`, is already
    /// the name of the declaration at `first_span`.
    fn duplicate_decl(&mut self, name: String, kind: DeclKind, span: Span, first_span: Span) {
        let first_kind = self.symbols.lookup_def(&name).map_or(kind, |id| self.symbols.get(id).kind);
        self.errors.push(ResolveError::new(ResolveErrorKind::DuplicateDecl { name, first_span, first_kind, kind }, span));
    }

    // ---------------- pass 1.5: collect methods ----------------

    /// Walk every `extend T:` block, validate the target is a known
    /// type, and register each contained method in the per-type method
    /// side-table. Runs after `collect_decls` so type DefIds are
    /// already in the symbol table — we look them up by name.
    fn collect_methods(&mut self, file: &File) {
        for decl in &file.decls {
            let Decl::Extend(ext) = decl else { continue };
            self.collect_one_extend(ext, file);
        }
    }

    fn collect_one_extend(&mut self, ext: &ExtendDecl, file: &File) {
        // 1. Resolve the target type by name. Must exist + be a Type.
        let type_def_id = match self.symbols.lookup_def(&ext.type_name.name) {
            Some(id) => {
                let entry = self.symbols.get(id);
                if entry.kind != DeclKind::Type {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::ExtendTargetNotAType(ext.type_name.name.clone()),
                        span: ext.type_name.span,
                    });
                    return;
                }
                id
            }
            None => {
                self.errors.push(ResolveError {
                    hint: None,
                    kind: ResolveErrorKind::ExtendTargetNotAType(ext.type_name.name.clone()),
                    span: ext.type_name.span,
                });
                return;
            }
        };

        // 2. Build a quick set of field names on this type so we can
        //    catch method/field collisions cheaply. Source of truth
        //    is the AST `TypeDecl` we find by walking `file.decls`
        //    once. v0.1 has no per-type field index in the resolver;
        //    This stays cheap rather than building one for one
        //    use site.
        let type_decl = file.decls.iter().find_map(|d| match d {
            Decl::Type(t) if t.name.name == ext.type_name.name => Some(t),
            _ => None,
        });
        let field_spans: HashMap<&str, Span> = type_decl
            .map(|t| {
                t.fields
                    .iter()
                    .map(|f| (f.name.name.as_str(), f.span))
                    .collect()
            })
            .unwrap_or_default();

        // 3. Walk the methods. Each one allocates a fresh DefId and
        //    lands in the per-type method-name table.
        let entry_table = self.methods.entry(type_def_id).or_default();
        for method in &ext.methods {
            let name = method.name().name.clone();
            let span = method.span();

            // Collision: a method every type already has.
            if crate::BUILTIN_METHODS_ON_EVERY_TYPE.contains(&name.as_str()) {
                self.errors.push(ResolveError {
                    hint: None,
                    kind: ResolveErrorKind::BuiltinMethodName {
                        type_name: ext.type_name.name.clone(),
                        method_name: name,
                    },
                    span,
                });
                continue;
            }

            // Collision: method vs field on same type.
            if let Some(&field_span) = field_spans.get(name.as_str()) {
                self.errors.push(ResolveError {
                    hint: None,
                    kind: ResolveErrorKind::MethodFieldCollision {
                        type_name: ext.type_name.name.clone(),
                        method_name: name,
                        field_span,
                    },
                    span,
                });
                continue;
            }

            // Collision: duplicate method on same type.
            if let Some(existing) = entry_table.get(&name) {
                self.errors.push(ResolveError {
                    hint: None,
                    kind: ResolveErrorKind::DuplicateMethod {
                        type_name: ext.type_name.name.clone(),
                        method_name: name,
                        first_span: existing.span,
                    },
                    span,
                });
                continue;
            }

            let kind = match &method.kind {
                ExtendMethodKind::Tool(_) => MethodKind::Tool,
                ExtendMethodKind::Prompt(_) => MethodKind::Prompt,
                ExtendMethodKind::Agent(_) => MethodKind::Agent,
            };
            // Allocate a DefId scoped to the method side-table —
            // intentionally NOT in the file's by-name namespace
            // (multiple types can share method names).
            let decl_kind = match kind {
                MethodKind::Tool => DeclKind::Tool,
                MethodKind::Prompt => DeclKind::Prompt,
                MethodKind::Agent => DeclKind::Agent,
            };
            let def_id = self.symbols.allocate_def(&name, decl_kind, span);
            entry_table.insert(
                name,
                MethodEntry {
                    def_id,
                    kind,
                    visibility: method.visibility.clone(),
                    span,
                },
            );
        }
    }

    // ---------------- pass 2 ----------------

    fn resolve_file(&mut self, file: &File) {
        for decl in &file.decls {
            match decl {
                Decl::Import(import) => {
                    for function in &import.python_functions {
                        for param in &function.params {
                            self.resolve_type_ref(&param.ty);
                        }
                        self.resolve_type_ref(&function.return_ty);
                    }
                }
                Decl::Type(t) => self.resolve_type_decl(t),
                Decl::Store(s) => self.resolve_store_decl(s),
                Decl::Table(t) => {
                    for field in &t.record.fields {
                        self.resolve_type_ref(&field.ty);
                    }
                    // `in library` names a database declared in this module.
                    if let Some(database) = &t.database {
                        match self.symbols.lookup(&database.name) {
                            Some(binding) => {
                                self.bindings.insert(database.span, binding);
                            }
                            None => self.errors.push(ResolveError {
                                hint: None,
                                kind: ResolveErrorKind::UndefinedName(database.name.clone()),
                                span: database.span,
                            }),
                        }
                    }
                }
                Decl::Database(_) => {}
                Decl::Tool(t) => self.resolve_tool_decl(t),
                Decl::Prompt(p) => self.resolve_prompt_decl(p),
                Decl::Agent(a) => self.resolve_agent_decl(a),
                Decl::Fn(f) => self.resolve_fn_decl(f),
                Decl::Eval(e) => self.resolve_eval_decl(e),
                Decl::Test(t) => self.resolve_test_decl(t),
                Decl::Fixture(f) => self.resolve_fixture_decl(f),
                Decl::Mock(m) => self.resolve_mock_decl(m),
                Decl::Effect(e) => self.resolve_effect_decl(e),
                Decl::Model(_) => {
                    // Phase 20h slice A: model decls register a name
                    // in the symbol table and carry a key-value field
                    // map. The fields don't reference anything in
                    // scope (values are literals — strings, numbers,
                    // cost literals, bools, or names treated as
                    // enum-ish tags), so resolution is a no-op beyond
                    // the name registration done in `collect_decls`.
                    // Slice B wires the fields into capability /
                    // dimension validation; slice C wires `route:`
                    // clauses that reference model names.
                }
                Decl::Server(s) => self.resolve_server_decl(s),
                Decl::Identity(_) => {
                    // An identity block carries only provider tags and
                    // session literals — nothing that references a name
                    // in scope, so resolution is the name registration
                    // already done in `collect_decls`. The checker
                    // (slice 51g) validates the providers and session
                    // config; slice 51h wires the auth routes.
                }
                Decl::Schedule(schedule) => {
                    // The agent the schedule runs, bound as a call's callee
                    // is, so the analyses follow it into this file or into
                    // the module a `use` name comes from. A target that names
                    // nothing is refused as any unknown name is, with the
                    // agent it is nearest to.
                    if let Some(def_id) = self.symbols.lookup_def(&schedule.target.name) {
                        self.bindings.insert(schedule.target.span, Binding::Decl(def_id));
                    } else {
                        let entries = self.symbols.entries();
                        let agents = entries
                            .iter()
                            .filter(|entry| matches!(entry.kind, DeclKind::Agent | DeclKind::ImportedUse))
                            .map(|entry| entry.name.as_str());
                        let hint = corvid_ast::spelling::nearest_name(&schedule.target.name, agents)
                            .map(|nearest| format!("did you mean `{nearest}`?"));
                        self.undefined(&schedule.target, hint);
                    }
                    for arg in &schedule.args {
                        self.resolve_expr(arg);
                    }
                    self.resolve_effect_row(&schedule.effect_row);
                }
                Decl::Traces(_) => {}
                Decl::Connector(c) => {
                    // 52g-1/3b: resolve the type references each operation's
                    // params / return declare, and its effect row. The
                    // `mock:` payload expression (52g-3b) is resolved in a
                    // scope where the operation's params are bound, so a
                    // mock may reference them (e.g. `mock: Repo(owner)`).
                    for op in &c.operations {
                        self.push_scope();
                        for param in &op.params {
                            self.resolve_type_ref(&param.ty);
                            let id = self.fresh_local();
                            self.current_scope_mut().insert(&param.name.name, id);
                            self.bindings.insert(param.name.span, Binding::Local(id));
                        }
                        self.resolve_type_ref(&op.return_ty);
                        self.resolve_effect_row(&op.effect_row);
                        if let Some(mock) = &op.mock {
                            self.resolve_expr(mock);
                        }
                        self.pop_scope();
                    }
                }
                Decl::Extend(ext) => {
                    // Resolve each method body
                    // the same way free agents/prompts/tools are
                    // resolved. Method bodies see the same scoping
                    // rules — there's no implicit `self` (the
                    // receiver is just the explicit first parameter,
                    // bound like any other param).
                    for method in &ext.methods {
                        match &method.kind {
                            ExtendMethodKind::Agent(a) => self.resolve_agent_decl(a),
                            ExtendMethodKind::Prompt(p) => self.resolve_prompt_decl(p),
                            ExtendMethodKind::Tool(t) => self.resolve_tool_decl(t),
                        }
                    }
                }
            }
        }
    }

    fn resolve_type_decl(&mut self, t: &TypeDecl) {
        for field in &t.fields {
            self.resolve_type_ref(&field.ty);
        }
    }

    fn resolve_store_decl(&mut self, s: &corvid_ast::StoreDecl) {
        for field in &s.fields {
            self.resolve_type_ref(&field.ty);
        }
    }

    fn resolve_effect_decl(&mut self, _e: &corvid_ast::EffectDecl) {
        // Dimension values are literals — no identifier resolution needed.
        // Future: if dimension values can reference types or other effects,
        // resolve those here.
    }

    fn resolve_effect_row(&mut self, row: &corvid_ast::EffectRow) {
        for effect_ref in &row.effects {
            match self.symbols.lookup(&effect_ref.name.name) {
                Some(Binding::Decl(id)) => {
                    let entry = self.symbols.get(id);
                    // A `uses` name is a local effect declaration OR
                    // a use-import (slice 45o) — the CHECKER verifies
                    // the imported target's kind and merges its
                    // dimensions into the effect registry.
                    if entry.kind != DeclKind::Effect && entry.kind != DeclKind::ImportedUse {
                        self.errors.push(ResolveError {
                            hint: None,
                            kind: ResolveErrorKind::UndefinedName(
                                effect_ref.name.name.clone(),
                            ),
                            span: effect_ref.span,
                        });
                    } else {
                        self.bindings.insert(effect_ref.name.span, Binding::Decl(id));
                    }
                }
                _ => {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(
                            effect_ref.name.name.clone(),
                        ),
                        span: effect_ref.span,
                    });
                }
            }
        }
    }

    fn resolve_tool_decl(&mut self, t: &ToolDecl) {
        for p in &t.params {
            self.resolve_type_ref(&p.ty);
        }
        self.resolve_type_ref(&t.return_ty);
        self.resolve_effect_row(&t.effect_row);
    }

    fn resolve_prompt_decl(&mut self, p: &PromptDecl) {
        self.push_scope();
        for param in &p.params {
            self.resolve_type_ref(&param.ty);
            let id = self.fresh_local();
            self.current_scope_mut().insert(&param.name.name, id);
            self.bindings.insert(param.name.span, Binding::Local(id));
        }
        self.resolve_type_ref(&p.return_ty);
        self.resolve_effect_row(&p.effect_row);
        if let Some(model) = &p.stream.escalate_to {
            if let Some(def_id) = self.symbols.lookup_def(&model.name) {
                self.bindings.insert(model.span, Binding::Decl(def_id));
            } else {
                self.errors.push(ResolveError {
                    hint: None,
                    kind: ResolveErrorKind::UndefinedName(model.name.clone()),
                    span: model.span,
                });
            }
        }
        // Phase 20h slice C: resolve each `route:` arm in the prompt's
        // parameter scope. Guard expressions can reference the prompt's
        // params and any declaration in the file. Model idents must
        // bind to a `model` declaration; non-model bindings are left
        // for the type checker to report.
        if let Some(route) = &p.route {
            for arm in &route.arms {
                if let corvid_ast::RoutePattern::Guard(expr) = &arm.pattern {
                    self.resolve_expr(expr);
                }
                if let Some(def_id) = self.symbols.lookup_def(&arm.model.name) {
                    self.bindings
                        .insert(arm.model.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(arm.model.name.clone()),
                        span: arm.model.span,
                    });
                }
            }
        }
        // Phase 20h slice E: resolve each `progressive:` stage's
        // model ident. Thresholds are numeric literals (no resolution
        // needed). Unknown model names produce `UndefinedName`.
        if let Some(chain) = &p.progressive {
            for stage in &chain.stages {
                if let Some(def_id) = self.symbols.lookup_def(&stage.model.name) {
                    self.bindings
                        .insert(stage.model.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(stage.model.name.clone()),
                        span: stage.model.span,
                    });
                }
            }
        }
        // Phase 20h slice I: resolve the `rollout` variant + baseline.
        if let Some(spec) = &p.rollout {
            for ident in [&spec.variant, &spec.baseline] {
                if let Some(def_id) = self.symbols.lookup_def(&ident.name) {
                    self.bindings.insert(ident.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(ident.name.clone()),
                        span: ident.span,
                    });
                }
            }
        }
        // Phase 20h slice F: resolve each `ensemble [...]` model ident.
        if let Some(spec) = &p.ensemble {
            for model in &spec.models {
                if let Some(def_id) = self.symbols.lookup_def(&model.name) {
                    self.bindings.insert(model.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(model.name.clone()),
                        span: model.span,
                    });
                }
            }
            if let Some(model) = &spec.disagreement_escalation {
                if let Some(def_id) = self.symbols.lookup_def(&model.name) {
                    self.bindings.insert(model.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(model.name.clone()),
                        span: model.span,
                    });
                }
            }
        }
        // Phase 20h slice G: resolve the three `adversarial:` stages.
        if let Some(spec) = &p.adversarial {
            for ident in [&spec.proposer, &spec.challenger, &spec.adjudicator] {
                if let Some(def_id) = self.symbols.lookup_def(&ident.name) {
                    self.bindings.insert(ident.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(ident.name.clone()),
                        span: ident.span,
                    });
                }
            }
        }
        self.pop_scope();
    }

    fn resolve_agent_decl(&mut self, a: &AgentDecl) {
        self.push_scope();
        for param in &a.params {
            self.resolve_type_ref(&param.ty);
            let id = self.fresh_local();
            self.current_scope_mut().insert(&param.name.name, id);
            self.bindings.insert(param.name.span, Binding::Local(id));
        }
        self.resolve_type_ref(&a.return_ty);
        self.resolve_effect_row(&a.effect_row);
        self.resolve_block(&a.body);
        self.pop_scope();
    }

    /// `fn` pure function (slice 45r) — params + body, no effect
    /// row (purity is CHECKER-enforced; nothing to resolve here).
    fn resolve_fn_decl(&mut self, f: &corvid_ast::FnDecl) {
        self.push_scope();
        for param in &f.params {
            self.resolve_type_ref(&param.ty);
            let id = self.fresh_local();
            self.current_scope_mut().insert(&param.name.name, id);
            self.bindings.insert(param.name.span, Binding::Local(id));
        }
        self.resolve_type_ref(&f.return_ty);
        self.resolve_block(&f.body);
        self.pop_scope();
    }

    fn resolve_server_decl(&mut self, s: &ServerDecl) {
        for route in &s.routes {
            self.resolve_http_route_decl(route);
        }
    }

    fn resolve_http_route_decl(&mut self, route: &HttpRouteDecl) {
        for param in &route.path_params {
            self.resolve_type_ref(&param.ty);
        }
        if let Some(query_ty) = &route.query_ty {
            self.resolve_type_ref(query_ty);
        }
        if let Some(body_ty) = &route.body_ty {
            self.resolve_type_ref(body_ty);
        }
        self.resolve_type_ref(&route.response.ty);
        self.resolve_effect_row(&route.effect_row);

        self.push_scope();
        self.route_values.clear();
        let path_id = self.fresh_local();
        self.current_scope_mut().insert("path", path_id);
        self.route_path_names = route.path_params.iter().map(|param| param.name.name.clone()).collect();
        if !route.path_params.is_empty() {
            self.route_values.push(("path", "holds the values named in the address".to_string()));
        }
        let mut route_locals = RouteLocals {
            path: path_id,
            query: None,
            body: None,
            actor: None,
        };
        if route.query_ty.is_some() {
            route_locals.query = Some(self.bind_route_value("query", "query"));
        }
        if route.body_ty.is_some() {
            // `form T` and `body T` both name the value `body`.
            let written = if route.form_encoded { "form" } else { "body" };
            route_locals.body = Some(self.bind_route_value("body", written));
        }
        // A route with a `requires` line binds `actor` in its body: the
        // signed-in person a policy requires (slice 51h), or, under
        // `requires anyone`, whoever is signed in, if anyone.
        if route.policy.is_some() {
            let actor_id = self.fresh_local();
            self.current_scope_mut().insert("actor", actor_id);
            route_locals.actor = Some(actor_id);
        }
        // Slice 52a: expose the route's request-local ids so IR lowering
        // can build a synthetic handler agent the runtime executes.
        let actor_bound = route_locals.actor;
        self.route_locals.insert(route.span, route_locals);
        self.in_route = true;
        self.resolve_block(&route.body);
        self.in_route = false;
        self.route_values.clear();
        self.route_path_names.clear();
        self.pop_scope();
        // A route that lets anyone in and never reads `actor` takes no
        // `actor`: its handler stays as it was, on both servers.
        let lets_anyone_in = route.policy.as_ref().is_some_and(|policy| !policy.requires_auth());
        if let (true, Some(actor_id)) = (lets_anyone_in, actor_bound) {
            if !self.bindings.values().any(|binding| matches!(binding, Binding::Local(id) if *id == actor_id)) {
                if let Some(locals) = self.route_locals.get_mut(&route.span) {
                    locals.actor = None;
                }
            }
        }
    }

    /// Binds `name` in a route's body to the value the route declares
    /// with the word `written` (`query T`, `body T`, `form T`), and keeps
    /// the pair so a body that reaches for the value under another name
    /// is told this one ([`Self::route_value_hint`]).
    fn bind_route_value(&mut self, name: &'static str, written: &str) -> LocalId {
        let id = self.fresh_local();
        self.current_scope_mut().insert(name, id);
        self.route_values.push((name, format!("is the value this route declares with `{written}`")));
        id
    }

    /// What to write for an undefined `name` in a route's body, when it is
    /// a word people reach for to mean the request's values: the names
    /// this route binds, said from the bindings themselves.
    fn route_value_hint(&self, name: &str) -> Option<String> {
        if self.route_path_names.iter().any(|named| named == name) {
            return Some(format!("a value in the address is read from `path`: `path.{name}`"));
        }
        // Only in a route that reads neither: one that reads either is told
        // below the name of what it reads, which is most likely what was
        // meant.
        let reads_nothing = self.in_route && !self.route_values.iter().any(|(bound, _)| matches!(*bound, "body" | "query"));
        let declared_with = match name {
            "body" if reads_nothing => Some(("body", "sends")),
            "query" if reads_nothing => Some(("query", "has in its address after the `?`")),
            _ => None,
        };
        if let Some((word, where_from)) = declared_with {
            return Some(format!("say on the route's first line what a request {where_from}, as `{word} NewBook` with a type of yours before the `->`, and `{word}` is that value"));
        }
        const WORDS_FOR_A_REQUEST: [&str; 6] = ["form", "body", "query", "request", "input", "params"];
        if !WORDS_FOR_A_REQUEST.contains(&name) || self.route_values.is_empty() {
            return None;
        }
        let values: Vec<String> = self.route_values.iter().map(|(bound, what)| format!("`{bound}` {what}")).collect();
        let (last, earlier) = values.split_last()?;
        let listed = if earlier.is_empty() { last.clone() } else { format!("{} and {last}", earlier.join(", ")) };
        Some(format!("in this route's body, {listed}"))
    }

    fn resolve_eval_decl(&mut self, e: &EvalDecl) {
        self.push_scope();
        self.resolve_block(&e.body);
        for assertion in &e.assertions {
            self.resolve_eval_assert(assertion);
        }
        self.pop_scope();
    }

    fn resolve_test_decl(&mut self, t: &TestDecl) {
        self.push_scope();
        self.resolve_block(&t.body);
        for assertion in &t.assertions {
            self.resolve_eval_assert(assertion);
        }
        self.pop_scope();
    }

    fn resolve_fixture_decl(&mut self, f: &corvid_ast::FixtureDecl) {
        self.push_scope();
        for param in &f.params {
            self.resolve_type_ref(&param.ty);
            let id = self.fresh_local();
            self.current_scope_mut().insert(&param.name.name, id);
            self.bindings.insert(param.name.span, Binding::Local(id));
        }
        self.resolve_type_ref(&f.return_ty);
        self.resolve_block(&f.body);
        self.pop_scope();
    }

    fn resolve_mock_decl(&mut self, m: &corvid_ast::MockDecl) {
        match &m.module {
            // `mock ai.lookup(...)`: the member is found in the module by
            // the checker, as a call's is. Only an import can stand before
            // the dot, so one declared nowhere is reported by the checker,
            // once, as an alias the file lacks.
            Some(module) => self.bind_alias(module, m.target.span),
            None => self.resolve_ident(&m.target),
        }
        self.push_scope();
        for param in &m.params {
            self.resolve_type_ref(&param.ty);
            let id = self.fresh_local();
            self.current_scope_mut().insert(&param.name.name, id);
            self.bindings.insert(param.name.span, Binding::Local(id));
        }
        self.resolve_type_ref(&m.return_ty);
        self.resolve_effect_row(&m.effect_row);
        self.resolve_block(&m.body);
        self.pop_scope();
    }

    fn resolve_eval_assert(&mut self, assertion: &EvalAssert) {
        match assertion {
            EvalAssert::Value { expr, .. } | EvalAssert::Snapshot { expr, .. } => {
                self.resolve_expr(expr)
            }
            EvalAssert::Similar { expr, expected, .. } => {
                self.resolve_expr(expr);
                self.resolve_expr(expected);
            }
            EvalAssert::Judged { expr, .. } => self.resolve_expr(expr),
            EvalAssert::Called { tool, .. } => self.resolve_ident(tool),
            EvalAssert::Approved { .. } => {}
            EvalAssert::StopsAt { call, .. } | EvalAssert::Refused { call, .. } => self.resolve_expr(call),
            EvalAssert::Cost { .. } => {}
            EvalAssert::Ordering { before, after, .. } => {
                self.resolve_ident(before);
                self.resolve_ident(after);
            }
        }
    }

    fn resolve_type_ref(&mut self, ty: &TypeRef) {
        match ty {
            TypeRef::Named { name, .. } => self.resolve_type_name(name),
            // `other.Amount`: an alias nothing declares is not reported
            // here. The checker says "no import alias `other` in scope",
            // which names what is wrong and where to fix it; an
            // "undefined name" here as well told the author twice.
            TypeRef::Qualified { alias, .. } => {
                self.bind_name(alias);
            }
            TypeRef::Generic { name, args, .. } => {
                self.resolve_type_name(name);
                // `Upload<Format>` (slice 51f): the argument is a
                // free-form format tag (`Pdf`, `Image`, `Xml`, ...),
                // not a type reference — skip resolving it so any tag
                // is accepted (the contract maps well-known tags to
                // MIME and falls back to octet-stream otherwise).
                if name.name == "Upload" {
                    return;
                }
                for arg in args {
                    self.resolve_type_ref(arg);
                }
            }
            TypeRef::Weak { inner, .. } => {
                self.resolve_type_ref(inner);
            }
            TypeRef::Function { params, ret, .. } => {
                for p in params {
                    self.resolve_type_ref(p);
                }
                self.resolve_type_ref(ret);
            }
            // An element type (`Float32`) and dimension names (`batch`)
            // are not declarations; the checker validates them.
            TypeRef::Tensor { .. } => {}
        }
    }

    fn resolve_block(&mut self, b: &Block) {
        for stmt in &b.stmts {
            self.resolve_stmt(stmt);
        }
    }

    fn resolve_stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let { name, ty, value, .. } => {
                if let Some(t) = ty {
                    self.resolve_type_ref(t);
                }
                // RHS is resolved *before* the LHS binding exists. This
                // mirrors Python semantics: `x = x + 1` reads the old `x`.
                self.resolve_expr(value);

                // Pythonic assignment: if `name` already exists in the
                // current function's scope, reuse its LocalId. That way
                // `total = total + x` in a loop mutates the same binding
                // across iterations instead of creating new ones.
                let id = match self
                    .scopes
                    .last()
                    .and_then(|s| s.lookup(&name.name))
                {
                    Some(existing) => existing,
                    None => {
                        let fresh = self.fresh_local();
                        self.current_scope_mut().insert(&name.name, fresh);
                        fresh
                    }
                };
                self.bindings.insert(name.span, Binding::Local(id));
            }
            Stmt::Return { value, .. } => {
                if let Some(e) = value {
                    self.resolve_expr(e);
                }
            }
            Stmt::Yield { value, .. } => self.resolve_expr(value),
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                self.resolve_expr(cond);
                self.resolve_block(then_block);
                if let Some(b) = else_block {
                    self.resolve_block(b);
                }
            }
            Stmt::For { var, iter, body, .. } => {
                self.resolve_expr(iter);
                let id = self.fresh_local();
                self.current_scope_mut().insert(&var.name, id);
                self.bindings.insert(var.span, Binding::Local(id));
                self.resolve_block(body);
            }
            Stmt::Atomic { body, .. } => {
                self.resolve_block(body);
            }
            Stmt::While { cond, body, .. } => {
                self.resolve_expr(cond);
                self.resolve_block(body);
            }
            Stmt::Destructure { pattern, value, .. } => {
                self.resolve_expr(value);
                self.resolve_pattern(pattern);
            }
            Stmt::Parallel { arms, .. } => {
                // All calls resolve BEFORE any arm name binds — an
                // arm cannot reference a sibling's result.
                for arm in arms {
                    self.resolve_expr(&arm.call);
                }
                for arm in arms {
                    let id = self.fresh_local();
                    self.current_scope_mut().insert(&arm.name.name, id);
                    self.bindings.insert(arm.name.span, Binding::Local(id));
                }
            }
            // Loop-flow statements bind and reference nothing.
            Stmt::Break { .. } | Stmt::Continue { .. } | Stmt::Pass { .. } => {}
            Stmt::Approve { action, .. } => self.resolve_approve_action(action),
            Stmt::Expr { expr, .. } => self.resolve_expr(expr),
            // Place assignment (45b): both the target place and the
            // value are reads of existing bindings — no new binding is
            // introduced (unlike Stmt::Let).
            Stmt::Assign { target, value, .. } => {
                self.resolve_expr(target);
                self.resolve_expr(value);
            }
        }
    }

    /// Resolve one `match` pattern (slice 45i).
    ///
    /// The subtle case is `Pattern::Name`: a bare name that resolves
    /// to a sum-type VARIANT (or the builtin `None`) is a variant
    /// pattern — record the decl binding so the checker/lowerer see
    /// it. Any other bare name BINDS the scrutinee: in a `match` arm as a
    /// new local of the arm (`arm_names.rs`), in a destructuring statement
    /// as a name of the body (reusing an existing same-name local, as
    /// `name = ...` does).
    fn resolve_pattern(&mut self, pattern: &corvid_ast::Pattern) {
        use corvid_ast::Pattern;
        match pattern {
            Pattern::Wildcard { .. } | Pattern::Literal { .. } => {}
            // `lib.Red`, `lib.Shade(n)`: a variant of a sum type another
            // module declares. The checker finds it through the module;
            // nothing here is a name of this file, and nothing binds.
            Pattern::Name { module: Some(_), .. } => {}
            Pattern::Variant { module: Some(_), args, .. } => {
                for arg in args {
                    self.resolve_pattern(arg);
                }
            }
            Pattern::Name { name, .. } => {
                if let Some(def_id) = self.symbols.lookup_def(&name.name) {
                    if self.symbols.get(def_id).kind == DeclKind::Variant {
                        self.bindings.insert(name.span, Binding::Decl(def_id));
                        return;
                    }
                }
                let unit = match name.name.as_str() {
                    "None" => Some(crate::scope::BuiltIn::None),
                    "Deleted" => Some(crate::scope::BuiltIn::Deleted),
                    other => corvid_ast::FailureKind::from_name(other).map(crate::scope::BuiltIn::FailureCase),
                };
                if let Some(unit) = unit {
                    self.bindings.insert(name.span, Binding::BuiltIn(unit));
                    return;
                }
                // A capitalized name is a variant to test for. One that
                // is not a variant in scope is an error and never a
                // binding: bound, a misspelled or unimported variant
                // would match every value.
                if name.name.chars().next().is_some_and(char::is_uppercase) {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::NotAVariant { name: name.name.clone(), nearest: self.nearest_variant(&name.name) },
                        span: name.span,
                    });
                    return;
                }
                self.bind_pattern_local(name);
            }
            Pattern::At { name, inner, .. } => {
                self.bind_pattern_local(name);
                self.resolve_pattern(inner);
            }
            Pattern::Variant { name, args, .. } => {
                // Resolve the constructor name (variant / Some / Ok /
                // Err); unknown names get the ordinary undefined-name
                // diagnostic via resolve of a synthetic ident use.
                if let Some(def_id) = self.symbols.lookup_def(&name.name) {
                    self.bindings.insert(name.span, Binding::Decl(def_id));
                } else if let Some(b) = self.lookup_builtin(&name.name) {
                    self.bindings.insert(name.span, Binding::BuiltIn(b));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(name.name.clone()),
                        span: name.span,
                    });
                }
                for arg in args {
                    self.resolve_pattern(arg);
                }
            }
            Pattern::Record { name, fields, .. } => {
                if let Some(def_id) = self.symbols.lookup_def(&name.name) {
                    self.bindings.insert(name.span, Binding::Decl(def_id));
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UndefinedName(name.name.clone()),
                        span: name.span,
                    });
                }
                for fp in fields {
                    match &fp.pattern {
                        Some(sub) => self.resolve_pattern(sub),
                        // Shorthand `{ amount }` binds the field name.
                        None => self.bind_pattern_local(&fp.name),
                    }
                }
            }
        }
    }

    /// The variant in scope whose name is closest to `name`, when one is
    /// within two edits of it.
    fn nearest_variant(&self, name: &str) -> Option<String> {
        let entries = self.symbols.entries();
        corvid_ast::spelling::nearest_name(
            name,
            entries.iter().filter(|entry| entry.kind == DeclKind::Variant).map(|entry| entry.name.as_str()),
        )
    }

    fn bind_pattern_local(&mut self, name: &Ident) {
        if self.in_arm_pattern {
            return self.bind_arm_pattern_name(name);
        }
        let id = match self.scopes.last().and_then(|s| s.lookup(&name.name)) {
            Some(existing) => existing,
            None => {
                let fresh = self.fresh_local();
                self.current_scope_mut().insert(&name.name, fresh);
                fresh
            }
        };
        self.bindings.insert(name.span, Binding::Local(id));
    }

    fn lookup_builtin(&self, name: &str) -> Option<crate::scope::BuiltIn> {
        use crate::scope::BuiltIn;
        Some(match name {
            "Some" => BuiltIn::Some,
            "None" => BuiltIn::None,
            "Ok" => BuiltIn::Ok,
            "Err" => BuiltIn::Err,
            "Changed" => BuiltIn::Changed,
            "Deleted" => BuiltIn::Deleted,
            "Taken" => BuiltIn::Taken,
            _ => return None,
        })
    }

    /// The action in an `approve Label(args...)` is descriptive — the
    /// top-level callee is a label, not a reference. The arguments are
    /// resolved normally.
    fn resolve_approve_action(&mut self, e: &Expr) {
        if let Expr::Call { callee, args, .. } = e {
            if let Expr::FieldAccess { target, .. } = callee.as_ref() {
                self.resolve_expr(target);
            }
            for arg in args {
                self.resolve_expr(arg);
            }
        } else {
            self.resolve_expr(e);
        }
    }

    fn resolve_expr(&mut self, e: &Expr) {
        match e {
            Expr::Literal { value: corvid_ast::Literal::String(text), span } => self.note_braced_names(text, *span, None),
            Expr::Literal { .. } => {}
            Expr::Ident { name, .. } => self.resolve_ident(name),
            Expr::Call { callee, args, span } => {
                match callee.as_ref() {
                    Expr::FieldAccess { target, field, .. } => match target.as_ref() {
                        Expr::Ident { name, .. } if !crate::names_a_module_member(&name.name, &field.name) => {
                            self.resolve_receiver_of_call(name)
                        }
                        _ => self.resolve_expr(callee),
                    },
                    _ => self.resolve_expr(callee),
                }
                self.resolve_call_values(callee, args, *span);
            }
            Expr::FieldAccess { target, field, .. } => match target.as_ref() {
                // `other.Red`, `other.LIMIT`: only a module has such a
                // member. An alias nothing declares is reported by the
                // checker, once, as an import the file lacks.
                Expr::Ident { name, .. } if crate::names_a_module_member(&name.name, &field.name) => {
                    self.bind_alias(name, field.span);
                }
                // Only the root of a dotted chain needs resolving; the
                // field name itself is validated by the type checker.
                _ => self.resolve_expr(target),
            },
            Expr::Index { target, index, .. } => {
                self.resolve_expr(target);
                self.resolve_expr(index);
            }
            Expr::BinOp { left, right, .. } => {
                self.resolve_expr(left);
                self.resolve_expr(right);
            }
            Expr::UnOp { operand, .. } => self.resolve_expr(operand),
            Expr::MapLiteral { entries, .. } => {
                for (k, v) in entries {
                    self.resolve_expr(k);
                    self.resolve_expr(v);
                }
            }
            // `match`: the scrutinee, then each arm in a scope of its own
            // (`arm_names.rs`).
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.resolve_expr(scrutinee);
                for arm in arms {
                    self.resolve_match_arm(arm);
                }
            }
            Expr::StructLiteral {
                name,
                fields,
                spread,
                ..
            } => {
                self.resolve_ident(name);
                for f in fields {
                    match &f.value {
                        Some(v) => self.resolve_expr(v),
                        // Shorthand `{ amount }` reads the local
                        // named `amount`.
                        None => self.resolve_ident(&f.name),
                    }
                }
                if let Some(s) = spread {
                    self.resolve_expr(s);
                }
            }
            Expr::Lambda { params, body, .. } => {
                // Lambda params live in their own scope: they shadow
                // outer locals inside the body and vanish after it.
                self.push_scope();
                for p in params {
                    let id = self.fresh_local();
                    self.current_scope_mut().insert(&p.name.name, id);
                    self.bindings.insert(p.name.span, Binding::Local(id));
                }
                self.resolve_expr(body);
                self.pop_scope();
            }
            Expr::List { items, .. } => {
                for item in items {
                    self.resolve_expr(item);
                }
            }
            Expr::ParallelFor { var, iterable, limit, body, .. } => {
                // The list and the limit are read where the statement is;
                // the item name lives only in the body, as a lambda's
                // parameter does.
                self.resolve_expr(iterable);
                self.resolve_expr(limit);
                self.push_scope();
                let id = self.fresh_local();
                self.current_scope_mut().insert(&var.name, id);
                self.bindings.insert(var.span, Binding::Local(id));
                self.resolve_expr(body);
                self.pop_scope();
            }
            Expr::TryPropagate { inner, .. } => self.resolve_expr(inner),
            Expr::TryRetry { body, fallback, failure, .. } => {
                self.resolve_expr(body);
                if let Some(fallback) = fallback {
                    // `else failure -> ...` binds the failure for the
                    // fallback alone.
                    self.push_scope();
                    if let Some(failure) = failure {
                        let id = self.fresh_local();
                        self.current_scope_mut().insert(&failure.name, id);
                        self.bindings.insert(failure.span, Binding::Local(id));
                    }
                    self.resolve_expr(fallback);
                    self.pop_scope();
                }
            }
            Expr::TrustBoundary { inner, .. } => self.resolve_expr(inner),
            Expr::Replay {
                trace,
                arms,
                else_body,
                ..
            } => {
                self.resolve_expr(trace);
                for arm in arms {
                    self.resolve_replay_arm(arm);
                }
                self.resolve_expr(else_body);
            }
        }
    }

    /// Resolve one replay arm: validate the pattern name, open a
    /// fresh scope with any arm-level captures (whole-event `as
    /// <ident>` binding + per-arg tool captures), then walk the
    /// arm body.
    fn resolve_replay_arm(&mut self, arm: &ReplayArm) {
        self.resolve_replay_pattern(&arm.pattern);

        // Arm body has access to its captures only; siblings don't
        // see each other's captures, and the `else` body sees none.
        self.push_scope();

        if let Some(capture) = &arm.capture {
            let id = self.fresh_local();
            self.current_scope_mut().insert(&capture.name, id);
            self.bindings.insert(capture.span, Binding::Local(id));
        }

        // Per-arg tool captures bind alongside the whole-event capture.
        if let ReplayPattern::Tool { arg, .. } = &arm.pattern {
            if let ToolArgPattern::Capture { name, span } = arg {
                let id = self.fresh_local();
                self.current_scope_mut().insert(&name.name, id);
                self.bindings.insert(*span, Binding::Local(id));
            }
        }

        self.resolve_expr(&arm.body);
        self.pop_scope();
    }

    /// Validate a replay pattern's name against the file's symbol
    /// table (for `llm` / `tool`) or the known-approval-labels set
    /// (for `approve`). Emits `UnknownReplay*` or
    /// `ReplayPatternKindMismatch` on failure; records the
    /// resolved binding in the pattern side-table on success.
    fn resolve_replay_pattern(&mut self, pattern: &ReplayPattern) {
        match pattern {
            ReplayPattern::Llm { prompt, span } => {
                match self.symbols.lookup_def(prompt) {
                    Some(def_id) => {
                        let entry = self.symbols.get(def_id);
                        if entry.kind == DeclKind::Prompt {
                            self.replay_pattern_bindings
                                .insert(*span, ReplayPatternBinding::Llm(def_id));
                        } else {
                            self.errors.push(ResolveError {
                                hint: None,
                                kind: ResolveErrorKind::ReplayPatternKindMismatch {
                                    name: prompt.clone(),
                                    expected_kind: "prompt",
                                    actual_kind: entry.kind.label(),
                                },
                                span: *span,
                            });
                        }
                    }
                    None => {
                        self.errors.push(ResolveError {
                            hint: None,
                            kind: ResolveErrorKind::UnknownReplayPrompt {
                                name: prompt.clone(),
                            },
                            span: *span,
                        });
                    }
                }
            }
            ReplayPattern::Tool { tool, span, .. } => {
                match self.symbols.lookup_def(tool) {
                    Some(def_id) => {
                        let entry = self.symbols.get(def_id);
                        if entry.kind == DeclKind::Tool {
                            self.replay_pattern_bindings
                                .insert(*span, ReplayPatternBinding::Tool(def_id));
                        } else {
                            self.errors.push(ResolveError {
                                hint: None,
                                kind: ResolveErrorKind::ReplayPatternKindMismatch {
                                    name: tool.clone(),
                                    expected_kind: "tool",
                                    actual_kind: entry.kind.label(),
                                },
                                span: *span,
                            });
                        }
                    }
                    None => {
                        self.errors.push(ResolveError {
                            hint: None,
                            kind: ResolveErrorKind::UnknownReplayTool {
                                name: tool.clone(),
                            },
                            span: *span,
                        });
                    }
                }
            }
            ReplayPattern::Approve { label, span } => {
                if self.known_approval_labels.contains(label) {
                    self.replay_pattern_bindings
                        .insert(*span, ReplayPatternBinding::Approve);
                } else {
                    self.errors.push(ResolveError {
                        hint: None,
                        kind: ResolveErrorKind::UnknownReplayApproval {
                            label: label.clone(),
                        },
                        span: *span,
                    });
                }
            }
        }
    }

    /// Walk the file once collecting every `approve Label(...)`
    /// site's label name. `approve` is only valid inside agent
    /// bodies today (top-level agents + agents-as-extend-methods);
    /// prompts carry template strings, not executable blocks.
    fn collect_approval_labels(&mut self, file: &File) {
        for decl in &file.decls {
            match decl {
                Decl::Agent(a) => collect_approval_labels_in_block(
                    &a.body,
                    &mut self.known_approval_labels,
                ),
                Decl::Extend(ext) => {
                    for method in &ext.methods {
                        if let ExtendMethodKind::Agent(a) = &method.kind {
                            collect_approval_labels_in_block(
                                &a.body,
                                &mut self.known_approval_labels,
                            );
                        }
                    }
                }
                Decl::Server(server) => {
                    for route in &server.routes {
                        collect_approval_labels_in_block(
                            &route.body,
                            &mut self.known_approval_labels,
                        );
                    }
                }
                _ => {}
            }
        }
    }

    fn resolve_ident(&mut self, id: &Ident) {
        if !self.bind_name(id) {
            let hint = self.route_value_hint(&id.name).or_else(|| crate::expected_words::what_corvid_writes(&id.name).map(str::to_string));
            self.undefined(id, hint);
        }
    }

    /// The alias of a use only an import can make (`other.Red`, `mock
    /// other.lookup`). One declared nowhere is left for the checker to
    /// report, once, as an import the file lacks.
    fn bind_alias(&mut self, alias: &Ident, member: Span) {
        if !self.bind_name(alias) {
            self.aliases_declared_nowhere.push((alias.name.clone(), alias.span.merge(member)));
        }
    }

    /// `other.thing(x)` with `other` declared nowhere: a module the file
    /// does not import, or a value never declared, written the same way.
    /// One error, an undefined name, whose help names the import too.
    fn resolve_receiver_of_call(&mut self, id: &Ident) {
        if !self.bind_name(id) {
            let hint = self.route_value_hint(&id.name).or_else(|| crate::expected_words::what_corvid_writes(&id.name).map(str::to_string)).or_else(|| {
                (id.name != "actor").then(|| {
                    format!("if `{0}` is a module, add `import \"./path\" as {0}` at the top of the file", id.name)
                })
            });
            self.undefined(id, hint);
        }
    }

    /// A name written where a type goes. One that is not declared is told
    /// what Corvid has for it, when it is a type other languages have, or
    /// the type of this file it is nearest to.
    fn resolve_type_name(&mut self, id: &Ident) {
        if !self.bind_name(id) {
            let hint = crate::expected_types::what_corvid_has(&id.name).map(str::to_string).or_else(|| {
                let declared = self.symbols.entries().iter().filter(|entry| entry.kind == DeclKind::Type).map(|entry| entry.name.as_str());
                corvid_ast::spelling::nearest_name(&id.name, declared).map(|nearest| format!("did you mean `{nearest}`?"))
            });
            self.undefined(id, hint);
        }
    }

    /// The local a name means here: the innermost one, from a lambda or a
    /// `match` arm out to the body around it.
    fn local_named(&self, name: &str) -> Option<LocalId> {
        self.scopes.iter().rev().find_map(|scope| scope.lookup(name))
    }

    /// Binds a use of `id` to what it names; `false` when nothing has
    /// the name.
    fn bind_name(&mut self, id: &Ident) -> bool {
        if let Some(local) = self.local_named(&id.name) {
            self.bindings.insert(id.span, Binding::Local(local));
            return true;
        }
        // Fall back to the file-level symbol table (includes built-ins).
        if let Some(b) = self.symbols.lookup(&id.name) {
            self.bindings.insert(id.span, b);
            return true;
        }
        false
    }

    fn undefined(&mut self, id: &Ident, hint: Option<String>) {
        // `actor` is a name Corvid gives a route that `requires` a
        // signed-in person. Used anywhere else it is not a misspelling,
        // and the message says where the person is.
        if let Some(error) = self.read_outside_its_arm(id) {
            self.errors.push(error);
            return;
        }
        let kind = if id.name == "actor" {
            ResolveErrorKind::NoSignedInPerson { in_route: self.in_route }
        } else {
            ResolveErrorKind::UndefinedName(id.name.clone())
        };
        self.errors.push(ResolveError { kind, span: id.span, hint });
    }

    // ---------------- scope helpers ----------------

    fn push_scope(&mut self) {
        self.scopes.push(LocalScope::default());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
        self.forget_arm_names_of_ended_scopes();
    }

    fn current_scope_mut(&mut self) -> &mut LocalScope {
        self.scopes
            .last_mut()
            .expect("no active local scope — push_scope not called")
    }

    fn fresh_local(&mut self) -> LocalId {
        let id = LocalId(self.next_local_id);
        self.next_local_id += 1;
        id
    }
}

/// Recursively walk a block collecting every `approve Label(...)`
/// site's label name into `out`. The label is the callee of a
/// `Call` expression inside a `Stmt::Approve`.
///
/// Every statement of the block is read, nested blocks included, through
/// the walk every such pass shares, so an `approve` inside a `while` or
/// an `atomic:` block is found as one inside an `if` is.
fn collect_approval_labels_in_block(block: &Block, out: &mut HashSet<String>) {
    corvid_ast::visit::walk_block(
        block,
        &mut |stmt| {
            if let Stmt::Approve { action: Expr::Call { callee, .. }, .. } = stmt {
                if let Expr::Ident { name, .. } = callee.as_ref() {
                    out.insert(name.name.clone());
                }
            }
        },
        &mut |_| {},
    );
}

