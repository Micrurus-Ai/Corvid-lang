//! Who uses a declaration, in every tier and module (compiler questions
//! for coding AIs, CQ-2): each call, form (`form_for`), button
//! (`button_for`), route handler or other reference to an action, agent,
//! prompt, tool or function, with the declaration that holds it and its
//! position, an action's assistant exposure, and each `mock` that replaces
//! a tool or prompt in a test file.
//!
//! It reads the resolver's bindings, the same ones go-to-definition and
//! find-references use, for the root module and every module the module
//! graph loads. A use in another module is found through that module's
//! imports: a `use name` binding, or `alias.name`.

use std::path::{Path, PathBuf};

use corvid_ast::{Decl, Expr, File};
use corvid_resolve::{Binding, DeclKind, DefId, ModuleImports, Resolved};

/// How a declaration is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UseKind {
    /// `name(...)`, `alias.name(...)`.
    Call,
    /// `form_for(name, ...)`: a form on a screen.
    Form,
    /// `button_for(name, ...)`: a button on a screen.
    Button,
    /// The action's `assistants:` line offers it to assistants.
    AssistantExposure,
    /// `mock name(...)`, `mock alias.name(...)`: a test file's stand-in
    /// for the tool or prompt, so a change to it can break the mock and
    /// the tests that run with it.
    Mock,
    /// Any other mention, such as passing it as a value.
    Reference,
}

/// One use of the declaration.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Caller {
    #[serde(rename = "use")]
    pub use_kind: UseKind,
    /// The declaration that holds the use: `agent board_controls`,
    /// `route POST /cards/move`, `test moves_a_card`.
    pub holder: String,
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    /// The holder's id in `corvid graph` (an agent's or action's name, or
    /// a route's `server:METHOD path`), so the graph lists the forms that
    /// call an action from this one search. `None` for a function, test or
    /// eval, which the graph does not draw.
    #[serde(skip)]
    pub graph_id: Option<String>,
}

/// One module as the search sees it.
struct ModuleView<'a> {
    path: PathBuf,
    source: &'a str,
    file: &'a File,
    resolved: &'a Resolved,
    imports: ModuleImports,
}

/// Every use of the declaration `name` in the program at `source_path`.
/// An unknown name is refused with the declarations it could have meant.
pub fn callers_of(source: &str, source_path: &Path, name: &str) -> Result<Vec<Caller>, String> {
    UseSearch::new(source, source_path)?.uses_of(name)
}

/// The program read once, to find the uses of any number of declarations:
/// `corvid graph` asks it for every action's forms and buttons.
pub struct UseSearch<'s> {
    source: &'s str,
    root_path: PathBuf,
    file: File,
    resolved: Resolved,
    modules: corvid_resolve::ModuleResolution,
}

impl<'s> UseSearch<'s> {
    pub fn new(source: &'s str, source_path: &Path) -> Result<Self, String> {
        let tokens = corvid_syntax::lex(source).map_err(|_| "the program does not lex; call `check`".to_string())?;
        let (file, _) = corvid_syntax::parse_file(&tokens);
        let resolved = crate::modules::resolve_at_path(&file, source_path, &|_| None);
        let (modules, _, _) = crate::modules::resolve_module_graph(&file, source_path, &|_| None);
        let root_path = source_path.canonicalize().unwrap_or_else(|_| source_path.to_path_buf());
        Ok(Self { source, root_path, file, resolved, modules })
    }

    /// The canonical path of the program's own file, as a use in it names.
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Every use of the declaration `name`. An unknown name is refused
    /// with the declarations it could have meant.
    pub fn uses_of(&self, name: &str) -> Result<Vec<Caller>, String> {
        let mut views = vec![ModuleView {
            path: self.root_path.clone(),
            source: self.source,
            file: &self.file,
            resolved: &self.resolved,
            imports: self.modules.root_import_map(),
        }];
        let mut loaded: Vec<_> = self.modules.all_modules.values().collect();
        loaded.sort_by(|a, b| a.path.cmp(&b.path));
        for module in loaded {
            views.push(ModuleView {
                path: module.path.clone(),
                source: module.source.as_str(),
                file: module.file.as_ref(),
                resolved: module.resolved.as_ref(),
                imports: module.imports.clone(),
            });
        }
        uses_in(&views, name)
    }
}

fn uses_in(views: &[ModuleView<'_>], name: &str) -> Result<Vec<Caller>, String> {
    // The module that declares `name` (not one that imports it).
    let declaring = views
        .iter()
        .position(|view| declared_here(view.resolved, name).is_some())
        .ok_or_else(|| unknown_name(views, name))?;
    let declaring_path = views[declaring].path.clone();

    let mut found = Vec::new();
    for (index, view) in views.iter().enumerate() {
        // The local `DefId`s that mean `name` in this module.
        let target: Option<DefId> = if index == declaring {
            declared_here(view.resolved, name)
        } else if view.imports.uses.get(name).is_some_and(|use_| same_path(&use_.module_path, &declaring_path)) {
            view.resolved.symbols.lookup_def(name)
        } else {
            None
        };
        // Aliases in this module that name the declaring module (`alias.name`).
        let aliases: Vec<&str> = view
            .imports
            .aliases
            .iter()
            .filter(|(_, path)| same_path(path, &declaring_path))
            .map(|(alias, _)| alias.as_str())
            .collect();
        if target.is_none() && aliases.is_empty() {
            continue;
        }
        collect_uses(view, name, target, &aliases, &mut found);
    }

    // An action offered to assistants is used by them, through its own line.
    if let Some(exposed) = views[declaring].file.decls.iter().find_map(|decl| match decl {
        Decl::Agent(agent) if agent.name.name == name => agent.action.as_ref().filter(|a| a.assistants.is_some()).map(|a| a.span),
        _ => None,
    }) {
        let view = &views[declaring];
        let (line, column) = corvid_ast::line_column(view.source, exposed.start);
        found.push(Caller {
            use_kind: UseKind::AssistantExposure,
            holder: format!("action {name}"),
            file: view.path.clone(),
            line,
            column,
            graph_id: Some(name.to_string()),
        });
    }
    found.sort_by(|a, b| (&a.file, a.line, a.column).cmp(&(&b.file, b.line, b.column)));
    found.dedup();
    Ok(found)
}

fn declared_here(resolved: &Resolved, name: &str) -> Option<DefId> {
    let id = resolved.symbols.lookup_def(name)?;
    let kind = resolved.symbols.get(id).kind;
    (!matches!(kind, DeclKind::Import | DeclKind::ImportedUse)).then_some(id)
}

fn same_path(a: &Path, b: &Path) -> bool {
    let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    canonical(a) == canonical(b)
}

fn unknown_name(views: &[ModuleView<'_>], name: &str) -> String {
    let lowered = name.to_ascii_lowercase();
    let mut near: Vec<String> = views
        .iter()
        .flat_map(|view| view.resolved.symbols.entries().iter())
        .filter(|entry| !matches!(entry.kind, DeclKind::Import | DeclKind::ImportedUse))
        .map(|entry| entry.name.clone())
        .filter(|candidate| {
            let candidate = candidate.to_ascii_lowercase();
            candidate.contains(&lowered) || lowered.contains(&candidate)
        })
        .collect();
    near.sort();
    near.dedup();
    if near.is_empty() {
        format!("no declaration named `{name}` in this program")
    } else {
        format!("no declaration named `{name}` in this program; did you mean {}?", near.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", "))
    }
}

/// A declaration that can hold a use: its holder label, its body, and the
/// expressions outside the body (a test's or eval's assertions).
struct Holder<'a> {
    label: String,
    graph_id: Option<String>,
    body: &'a corvid_ast::Block,
    extra: Vec<&'a Expr>,
}

/// The expressions an assertion checks.
fn assertion_exprs(assertions: &[corvid_ast::EvalAssert]) -> Vec<&Expr> {
    use corvid_ast::EvalAssert;
    let mut exprs = Vec::new();
    for assertion in assertions {
        match assertion {
            EvalAssert::Value { expr, .. }
            | EvalAssert::Snapshot { expr, .. }
            | EvalAssert::Judged { expr, .. }
            | EvalAssert::StopsAt { call: expr, .. }
            | EvalAssert::Refused { call: expr, .. } => exprs.push(expr),
            EvalAssert::Similar { expr, expected, .. } => {
                exprs.push(expr);
                exprs.push(expected);
            }
            EvalAssert::Called { .. } | EvalAssert::Approved { .. } | EvalAssert::Cost { .. } | EvalAssert::Ordering { .. } => {}
        }
    }
    exprs
}

fn holders(file: &File) -> Vec<Holder<'_>> {
    let mut found = Vec::new();
    for decl in &file.decls {
        match decl {
            Decl::Agent(agent) => {
                let kind = if agent.action.is_some() { "action" } else { "agent" };
                found.push(Holder {
                    label: format!("{kind} {}", agent.name.name),
                    graph_id: Some(agent.name.name.clone()),
                    body: &agent.body,
                    extra: Vec::new(),
                });
            }
            Decl::Fn(function) => found.push(Holder {
                label: format!("calc {}", function.name.name),
                graph_id: None,
                body: &function.body,
                extra: Vec::new(),
            }),
            Decl::Test(test) => found.push(Holder {
                label: format!("test {}", test.name.name),
                graph_id: None,
                body: &test.body,
                extra: assertion_exprs(&test.assertions),
            }),
            Decl::Mock(mock) => found.push(Holder {
                label: format!("mock {}", mock.written_target()),
                graph_id: None,
                body: &mock.body,
                extra: Vec::new(),
            }),
            Decl::Fixture(fixture) => found.push(Holder {
                label: format!("fixture {}", fixture.name.name),
                graph_id: None,
                body: &fixture.body,
                extra: Vec::new(),
            }),
            Decl::Eval(eval) => found.push(Holder {
                label: format!("eval {}", eval.name.name),
                graph_id: None,
                body: &eval.body,
                extra: assertion_exprs(&eval.assertions),
            }),
            Decl::Server(server) => {
                for route in &server.routes {
                    found.push(Holder {
                        label: format!("route {} {}", route.method.as_str(), route.path),
                        graph_id: Some(crate::agent_graph::route_id(server, route)),
                        body: &route.body,
                        extra: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
    found
}

fn collect_uses(view: &ModuleView<'_>, name: &str, target: Option<DefId>, aliases: &[&str], found: &mut Vec<Caller>) {
    let means_target = |expr: &Expr| -> bool {
        match expr {
            Expr::Ident { span, .. } => {
                target.is_some() && matches!(view.resolved.bindings.get(span), Some(Binding::Decl(id)) if Some(*id) == target)
            }
            Expr::FieldAccess { target: base, field, .. } => {
                field.name == name && matches!(base.as_ref(), Expr::Ident { name: alias, .. } if aliases.contains(&alias.name.as_str()))
            }
            _ => false,
        }
    };
    for Holder { label: holder, graph_id, body, extra } in holders(view.file) {
        let mut classified: Vec<(usize, UseKind)> = Vec::new();
        let mut mentions: Vec<usize> = Vec::new();
        let mut on_expr = |expr: &Expr| {
            if let Expr::Call { callee, args, .. } = expr {
                if means_target(callee) {
                    classified.push((expr_start(callee), UseKind::Call));
                }
                if let Expr::Ident { name: builtin, .. } = callee.as_ref() {
                    let kind = match builtin.name.as_str() {
                        "form_for" => Some(UseKind::Form),
                        "button_for" => Some(UseKind::Button),
                        _ => None,
                    };
                    if let (Some(kind), Some(first)) = (kind, args.first()) {
                        if means_target(first) {
                            classified.push((expr_start(first), kind));
                        }
                    }
                }
            }
            if means_target(expr) {
                mentions.push(expr_start(expr));
            }
        };
        corvid_ast::visit::walk_block(body, &mut |_| {}, &mut on_expr);
        for expr in extra {
            corvid_ast::visit::walk_expr(expr, &mut on_expr);
        }
        for start in mentions {
            let use_kind = classified.iter().find(|(at, _)| *at == start).map(|(_, kind)| *kind).unwrap_or(UseKind::Reference);
            let (line, column) = corvid_ast::line_column(view.source, start);
            found.push(Caller { use_kind, holder: holder.clone(), file: view.path.clone(), line, column, graph_id: graph_id.clone() });
        }
    }
    // A mock replaces the declaration: by its name (declared here or
    // brought in with `use`), or through an alias of the declaring module.
    for decl in &view.file.decls {
        let Decl::Mock(mock) = decl else { continue };
        let replaces = match &mock.module {
            None => target.is_some() && corvid_resolve::mock_replaces(mock, view.resolved) == target,
            Some(alias) => mock.target.name == name && aliases.contains(&alias.name.as_str()),
        };
        if replaces {
            let written = mock.module.as_ref().unwrap_or(&mock.target);
            let (line, column) = corvid_ast::line_column(view.source, written.span.start);
            found.push(Caller {
                use_kind: UseKind::Mock,
                holder: format!("mock {}", mock.written_target()),
                file: view.path.clone(),
                line,
                column,
                graph_id: None,
            });
        }
    }
}

fn expr_start(expr: &Expr) -> usize {
    match expr {
        Expr::Ident { span, .. } | Expr::FieldAccess { span, .. } => span.start,
        other => other.span().start,
    }
}

