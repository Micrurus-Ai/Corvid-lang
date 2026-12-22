//! Post-resolution dependency graph: which declarations reference
//! which other declarations.
//!
//! Built by walking the resolver's `bindings` side-table and the AST
//! to attribute each identifier use to its enclosing declaration.
//! Produces both forward deps (what does X use?) and reverse deps
//! (what uses X?) for the REPL's redefinition cascade.
//!
//! A `mock` is an edge of its own kind, "replaces". It declares no name,
//! so it is not a node: it is an edge from the file that holds it to the
//! tool or prompt it replaces (`mock lookup(...)`, declared here or
//! brought in with `use`) or to the import alias it reaches it through
//! (`mock ai.lookup(...)`). It is kept apart from the "uses" edges because
//! a mock does not call its target, and the REPL's redefinition cascade,
//! which reads the "uses" edges, has no mock to recompile.

use crate::resolver::Resolved;
use crate::scope::{Binding, DefId};
use corvid_ast::{Block, Decl, Expr, File, MockDecl, Param, Span, Stmt, TypeRef};
use std::collections::{HashMap, HashSet};

/// Forward + reverse dependency edges between top-level declarations,
/// and the file's mocks.
#[derive(Debug, Clone, Default)]
pub struct DepGraph {
    pub forward: HashMap<DefId, HashSet<DefId>>,
    pub reverse: HashMap<DefId, HashSet<DefId>>,
    /// Each `mock` of the file, with what it replaces and uses.
    pub mocks: Vec<MockEdge>,
}

/// A `mock`: an edge from the file that holds it to what it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockEdge {
    /// The target as written: `lookup` or `ai.lookup`.
    pub written: String,
    /// What the mock replaces among this file's names: the tool or prompt
    /// for `mock lookup(...)` (its declaration, or the `use` that brings
    /// it in), the import alias for `mock ai.lookup(...)`.
    pub replaces: DefId,
    /// The member of the module the alias names, for `mock ai.lookup(...)`.
    pub member: Option<String>,
    /// What the mock's parameters, return type and body use.
    pub uses: HashSet<DefId>,
    pub span: Span,
}

impl DepGraph {
    /// The mocks that replace `id`, or reach a member through it when it
    /// is an import alias.
    pub fn mocks_replacing(&self, id: DefId) -> Vec<&MockEdge> {
        self.mocks.iter().filter(|mock| mock.replaces == id).collect()
    }

    /// The mocks whose parameters, return type or body use `id`.
    pub fn mocks_using(&self, id: DefId) -> Vec<&MockEdge> {
        self.mocks.iter().filter(|mock| mock.uses.contains(&id)).collect()
    }

    pub fn dependents_of(&self, id: DefId) -> HashSet<DefId> {
        self.reverse.get(&id).cloned().unwrap_or_default()
    }

    pub fn transitive_dependents(&self, id: DefId) -> HashSet<DefId> {
        let mut visited = HashSet::new();
        let mut queue = vec![id];
        while let Some(current) = queue.pop() {
            if let Some(deps) = self.reverse.get(&current) {
                for &dep in deps {
                    if visited.insert(dep) {
                        queue.push(dep);
                    }
                }
            }
        }
        visited
    }

    pub fn dependencies_of(&self, id: DefId) -> HashSet<DefId> {
        self.forward.get(&id).cloned().unwrap_or_default()
    }
}

/// Build the dependency graph from a resolved file.
pub fn build_dep_graph(file: &File, resolved: &Resolved) -> DepGraph {
    let mut graph = DepGraph::default();

    for decl in &file.decls {
        if let Decl::Mock(mock) = decl {
            if let Some(replaces) = mock_replaces(mock, resolved) {
                let mut uses = HashSet::new();
                collect_decl_deps(decl, resolved, &mut uses);
                graph.mocks.push(MockEdge {
                    written: mock.written_target(),
                    replaces,
                    member: mock.module.as_ref().map(|_| mock.target.name.clone()),
                    uses,
                    span: mock.span,
                });
            }
            continue;
        }
        let owner_id = match decl_def_id(decl, resolved) {
            Some(id) => id,
            None => continue,
        };

        let mut deps = HashSet::new();
        collect_decl_deps(decl, resolved, &mut deps);
        deps.remove(&owner_id);

        for &dep_id in &deps {
            graph.reverse.entry(dep_id).or_default().insert(owner_id);
        }
        graph.forward.insert(owner_id, deps);
    }

    graph
}

/// What a `mock` replaces among its file's names, from the binding the
/// resolver gave the name it wrote: the target for `mock lookup(...)`,
/// the import alias for `mock ai.lookup(...)`. `None` when that name is
/// undefined, which the resolver has already reported.
pub fn mock_replaces(mock: &MockDecl, resolved: &Resolved) -> Option<DefId> {
    let written = mock.module.as_ref().unwrap_or(&mock.target);
    match resolved.bindings.get(&written.span) {
        Some(Binding::Decl(id)) => Some(*id),
        _ => None,
    }
}

fn decl_def_id(decl: &Decl, resolved: &Resolved) -> Option<DefId> {
    let name = decl_name(decl)?;
    resolved.symbols.lookup_def(name)
}

pub fn decl_name(decl: &Decl) -> Option<&str> {
    match decl {
        Decl::Import(d) => d.alias.as_ref().map(|a| a.name.as_str()),
        Decl::Type(d) => Some(&d.name.name),
        Decl::Store(d) => Some(&d.name.name),
        Decl::Table(d) => Some(&d.record.name.name),
        Decl::Database(d) => Some(&d.name.name),
        Decl::Tool(d) => Some(&d.name.name),
        Decl::Prompt(d) => Some(&d.name.name),
        Decl::Agent(d) => Some(&d.name.name),
        Decl::Fn(d) => Some(&d.name.name),
        Decl::Eval(d) => Some(&d.name.name),
        Decl::Test(d) => Some(&d.name.name),
        Decl::Fixture(d) => Some(&d.name.name),
        Decl::Server(d) => Some(&d.name.name),
        Decl::Identity(d) => Some(&d.name.name),
        Decl::Connector(d) => Some(&d.name.name),
        Decl::Traces(_) => None,
        Decl::Mock(_) | Decl::Extend(_) | Decl::Effect(_) | Decl::Model(_) | Decl::Schedule(_) => {
            None
        }
    }
}

fn collect_decl_deps(decl: &Decl, resolved: &Resolved, deps: &mut HashSet<DefId>) {
    match decl {
        Decl::Agent(agent) => {
            collect_params_deps(&agent.params, resolved, deps);
            collect_typeref_dep(&agent.return_ty, resolved, deps);
            collect_block_deps(&agent.body, resolved, deps);
        }
        Decl::Fn(f) => {
            collect_params_deps(&f.params, resolved, deps);
            collect_typeref_dep(&f.return_ty, resolved, deps);
            collect_block_deps(&f.body, resolved, deps);
        }
        Decl::Eval(eval) => {
            collect_block_deps(&eval.body, resolved, deps);
            for assertion in &eval.assertions {
                collect_assert_deps(assertion, resolved, deps);
            }
        }
        Decl::Test(test) => {
            collect_block_deps(&test.body, resolved, deps);
            for assertion in &test.assertions {
                collect_assert_deps(assertion, resolved, deps);
            }
        }
        Decl::Fixture(fixture) => {
            collect_params_deps(&fixture.params, resolved, deps);
            collect_typeref_dep(&fixture.return_ty, resolved, deps);
            collect_block_deps(&fixture.body, resolved, deps);
        }
        Decl::Mock(mock) => {
            collect_params_deps(&mock.params, resolved, deps);
            collect_typeref_dep(&mock.return_ty, resolved, deps);
            collect_block_deps(&mock.body, resolved, deps);
        }
        Decl::Tool(tool) => {
            collect_params_deps(&tool.params, resolved, deps);
            collect_typeref_dep(&tool.return_ty, resolved, deps);
        }
        Decl::Prompt(prompt) => {
            collect_params_deps(&prompt.params, resolved, deps);
            collect_typeref_dep(&prompt.return_ty, resolved, deps);
        }
        Decl::Type(ty) => {
            for field in &ty.fields {
                collect_typeref_dep(&field.ty, resolved, deps);
            }
        }
        Decl::Store(store) => {
            for field in &store.fields {
                collect_typeref_dep(&field.ty, resolved, deps);
            }
        }
        Decl::Table(table) => {
            for field in &table.record.fields {
                collect_typeref_dep(&field.ty, resolved, deps);
            }
            if let Some(database) = &table.database {
                if let Some(crate::Binding::Decl(id)) = resolved.bindings.get(&database.span) {
                    deps.insert(*id);
                }
            }
        }
        // A database declares no dependencies; a table that names its
        // database with `in` orders after it (handled with the table).
        Decl::Database(_) => {}
        Decl::Server(server) => {
            for route in &server.routes {
                for param in &route.path_params {
                    collect_typeref_dep(&param.ty, resolved, deps);
                }
                if let Some(query_ty) = &route.query_ty {
                    collect_typeref_dep(query_ty, resolved, deps);
                }
                if let Some(body_ty) = &route.body_ty {
                    collect_typeref_dep(body_ty, resolved, deps);
                }
                collect_typeref_dep(&route.response.ty, resolved, deps);
                collect_block_deps(&route.body, resolved, deps);
            }
        }
        Decl::Schedule(schedule) => {
            for arg in &schedule.args {
                collect_expr_deps(arg, resolved, deps);
            }
        }
        Decl::Traces(_) => {}
        Decl::Connector(connector) => {
            // A connector's operations reference the types their params
            // and returns declare — collect those as deps so a connector
            // orders after the types it uses.
            for op in &connector.operations {
                collect_params_deps(&op.params, resolved, deps);
                collect_typeref_dep(&op.return_ty, resolved, deps);
            }
        }
        // An identity block references no other declaration — its
        // provider tags and session literals are self-contained.
        Decl::Import(_) | Decl::Extend(_) | Decl::Effect(_) | Decl::Model(_) | Decl::Identity(_) => {}
    }
}

fn collect_assert_deps(
    assertion: &corvid_ast::EvalAssert,
    resolved: &Resolved,
    deps: &mut HashSet<DefId>,
) {
    match assertion {
        corvid_ast::EvalAssert::Value { expr, .. }
        | corvid_ast::EvalAssert::Snapshot { expr, .. }
        | corvid_ast::EvalAssert::Judged { expr, .. }
        | corvid_ast::EvalAssert::StopsAt { call: expr, .. }
        | corvid_ast::EvalAssert::Refused { call: expr, .. } => {
            collect_expr_deps(expr, resolved, deps);
        }
        corvid_ast::EvalAssert::Similar { expr, expected, .. } => {
            collect_expr_deps(expr, resolved, deps);
            collect_expr_deps(expected, resolved, deps);
        }
        corvid_ast::EvalAssert::Called { tool, .. } => {
            if let Some(Binding::Decl(id)) = resolved.bindings.get(&tool.span) {
                deps.insert(*id);
            }
        }
        corvid_ast::EvalAssert::Approved { .. } | corvid_ast::EvalAssert::Cost { .. } => {}
        corvid_ast::EvalAssert::Ordering { before, after, .. } => {
            for ident in [before, after] {
                if let Some(Binding::Decl(id)) = resolved.bindings.get(&ident.span) {
                    deps.insert(*id);
                }
            }
        }
    }
}

fn collect_params_deps(params: &[Param], resolved: &Resolved, deps: &mut HashSet<DefId>) {
    for param in params {
        collect_typeref_dep(&param.ty, resolved, deps);
    }
}

fn collect_typeref_dep(ty: &TypeRef, resolved: &Resolved, deps: &mut HashSet<DefId>) {
    match ty {
        TypeRef::Named { name, .. } => {
            if let Some(id) = resolved.symbols.lookup_def(&name.name) {
                deps.insert(id);
            }
        }
        TypeRef::Qualified { alias, .. } => {
            if let Some(id) = resolved.symbols.lookup_def(&alias.name) {
                deps.insert(id);
            }
        }
        TypeRef::Generic { name, args, .. } => {
            if let Some(id) = resolved.symbols.lookup_def(&name.name) {
                deps.insert(id);
            }
            for arg in args {
                collect_typeref_dep(arg, resolved, deps);
            }
        }
        TypeRef::Weak { inner, .. } => {
            collect_typeref_dep(inner, resolved, deps);
        }
        // An element type and dimension names are not declarations.
        TypeRef::Tensor { .. } => {}
        TypeRef::Function { params, ret, .. } => {
            for p in params {
                collect_typeref_dep(p, resolved, deps);
            }
            collect_typeref_dep(ret, resolved, deps);
        }
    }
}

fn collect_block_deps(block: &Block, resolved: &Resolved, deps: &mut HashSet<DefId>) {
    for stmt in &block.stmts {
        collect_stmt_deps(stmt, resolved, deps);
    }
}

fn collect_stmt_deps(stmt: &Stmt, resolved: &Resolved, deps: &mut HashSet<DefId>) {
    match stmt {
        Stmt::Let { value, .. } => {
            collect_expr_deps(value, resolved, deps);
        }
        Stmt::Return {
            value: Some(value), ..
        } => {
            collect_expr_deps(value, resolved, deps);
        }
        Stmt::Return { value: None, .. } => {}
        Stmt::Yield { value, .. } => {
            collect_expr_deps(value, resolved, deps);
        }
        Stmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            collect_expr_deps(cond, resolved, deps);
            collect_block_deps(then_block, resolved, deps);
            if let Some(eb) = else_block {
                collect_block_deps(eb, resolved, deps);
            }
        }
        Stmt::For { iter, body, .. } => {
            collect_expr_deps(iter, resolved, deps);
            collect_block_deps(body, resolved, deps);
        }
        Stmt::Atomic { body, .. } => {
            collect_block_deps(body, resolved, deps);
        }
        Stmt::While { cond, body, .. } => {
            collect_expr_deps(cond, resolved, deps);
            collect_block_deps(body, resolved, deps);
        }
        Stmt::Destructure { value, .. } => {
            collect_expr_deps(value, resolved, deps);
        }
        Stmt::Parallel { arms, .. } => {
            for arm in arms {
                collect_expr_deps(&arm.call, resolved, deps);
            }
        }
        Stmt::Break { .. } | Stmt::Continue { .. } | Stmt::Pass { .. } => {}
        Stmt::Approve { action, .. } => {
            collect_expr_deps(action, resolved, deps);
        }
        Stmt::Expr { expr, .. } => {
            collect_expr_deps(expr, resolved, deps);
        }
        Stmt::Assign { target, value, .. } => {
            collect_expr_deps(target, resolved, deps);
            collect_expr_deps(value, resolved, deps);
        }
    }
}

fn collect_expr_deps(expr: &Expr, resolved: &Resolved, deps: &mut HashSet<DefId>) {
    match expr {
        Expr::Ident { span, .. } => {
            if let Some(Binding::Decl(id)) = resolved.bindings.get(span) {
                deps.insert(*id);
            }
        }
        Expr::Call { callee, args, .. } => {
            collect_expr_deps(callee, resolved, deps);
            for arg in args {
                collect_expr_deps(arg, resolved, deps);
            }
        }
        Expr::Lambda { body, .. } => {
            collect_expr_deps(body, resolved, deps);
        }
        Expr::ParallelFor { iterable, limit, body, .. } => {
            collect_expr_deps(iterable, resolved, deps);
            collect_expr_deps(limit, resolved, deps);
            collect_expr_deps(body, resolved, deps);
        }
        Expr::StructLiteral {
            name,
            fields,
            spread,
            ..
        } => {
            if let Some(Binding::Decl(id)) = resolved.bindings.get(&name.span) {
                deps.insert(*id);
            }
            for f in fields {
                if let Some(v) = &f.value {
                    collect_expr_deps(v, resolved, deps);
                }
            }
            if let Some(s) = spread {
                collect_expr_deps(s, resolved, deps);
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_expr_deps(target, resolved, deps);
        }
        Expr::Index { target, index, .. } => {
            collect_expr_deps(target, resolved, deps);
            collect_expr_deps(index, resolved, deps);
        }
        Expr::BinOp { left, right, .. } => {
            collect_expr_deps(left, resolved, deps);
            collect_expr_deps(right, resolved, deps);
        }
        Expr::UnOp { operand, .. } => {
            collect_expr_deps(operand, resolved, deps);
        }
        Expr::MapLiteral { entries, .. } => {
            for (k, v) in entries {
                collect_expr_deps(k, resolved, deps);
                collect_expr_deps(v, resolved, deps);
            }
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            collect_expr_deps(scrutinee, resolved, deps);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    collect_expr_deps(g, resolved, deps);
                }
                collect_expr_deps(&arm.body, resolved, deps);
            }
        }
        Expr::List { items, .. } => {
            for item in items {
                collect_expr_deps(item, resolved, deps);
            }
        }
        Expr::TryPropagate { inner, .. } => {
            collect_expr_deps(inner, resolved, deps);
        }
        Expr::TrustBoundary { inner: body, .. } => {
            collect_expr_deps(body, resolved, deps);
        }
        Expr::TryRetry { body, fallback, .. } => {
            collect_expr_deps(body, resolved, deps);
            if let Some(fallback) = fallback {
                collect_expr_deps(fallback, resolved, deps);
            }
        }
        Expr::Replay {
            trace,
            arms,
            else_body,
            ..
        } => {
            collect_expr_deps(trace, resolved, deps);
            for arm in arms {
                collect_expr_deps(&arm.body, resolved, deps);
            }
            collect_expr_deps(else_body, resolved, deps);
        }
        Expr::Literal { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_syntax::{lex, parse_file};

    fn graph_of(src: &str) -> (DepGraph, Resolved) {
        let tokens = lex(src).expect("lex failed");
        let (file, parse_errs) = parse_file(&tokens);
        assert!(parse_errs.is_empty(), "parse errors: {parse_errs:?}");
        let resolved = crate::resolve(&file);
        assert!(resolved.errors.is_empty(), "resolve errors: {:?}", resolved.errors);
        (build_dep_graph(&file, &resolved), resolved)
    }

    fn id(resolved: &Resolved, name: &str) -> DefId {
        resolved.symbols.lookup_def(name).unwrap_or_else(|| panic!("`{name}` is declared"))
    }

    #[test]
    fn a_mock_of_a_tool_in_the_same_file_replaces_its_declaration() {
        let (graph, resolved) = graph_of(
            "type Doc:\n    id: String\n\ntool lookup(id: String) -> String\n\ncalc wrap(text: String) -> String:\n    return text\n\nmock lookup(id: String) -> String:\n    return wrap(id)\n\ntest t:\n    assert lookup(\"7\") == \"7\"\n",
        );
        let mocks = graph.mocks_replacing(id(&resolved, "lookup"));
        assert_eq!(mocks.len(), 1, "{graph:#?}");
        assert_eq!(mocks[0].written, "lookup");
        assert_eq!(mocks[0].member, None);
        // What the mock's body calls is an edge of the mock too.
        assert_eq!(graph.mocks_using(id(&resolved, "wrap")).len(), 1, "{graph:#?}");
        assert!(graph.mocks_using(id(&resolved, "Doc")).is_empty(), "{graph:#?}");
    }

    #[test]
    fn a_mock_through_a_module_imported_whole_replaces_through_the_alias() {
        let (graph, resolved) = graph_of(
            "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n",
        );
        let mocks = graph.mocks_replacing(id(&resolved, "ai"));
        assert_eq!(mocks.len(), 1, "{graph:#?}");
        assert_eq!(mocks[0].written, "ai.lookup");
        assert_eq!(mocks[0].member.as_deref(), Some("lookup"));
    }

    #[test]
    fn a_mock_of_a_name_brought_in_with_use_replaces_the_use() {
        let (graph, resolved) = graph_of(
            "import \"./ai\" use lookup\n\nmock lookup(id: String) -> String:\n    return id\n\ntest t:\n    assert lookup(\"7\") == \"7\"\n",
        );
        let mocks = graph.mocks_replacing(id(&resolved, "lookup"));
        assert_eq!(mocks.len(), 1, "{graph:#?}");
        assert_eq!(mocks[0].written, "lookup");
        // A mock is not a declaration, so the "uses" edges the REPL's
        // redefinition cascade reads hold only the test that calls it.
        assert_eq!(graph.dependents_of(id(&resolved, "lookup")), HashSet::from([id(&resolved, "t")]), "{graph:#?}");
    }
}
