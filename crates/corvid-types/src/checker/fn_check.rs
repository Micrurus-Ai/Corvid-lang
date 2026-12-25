//! `fn` pure-function checking (slice 45r).
//!
//! A `fn` body must be statically EFFECT-FREE: it may call other
//! `fn`s and pure builtins (constructors, `range`, the
//! builtin-method table), but no tools, prompts, agents, or
//! fixtures, no `approve`, no `ask`/`choose`, no `replay` blocks,
//! and no `yield`. That guarantee is what makes a `fn` callable
//! from `@deterministic` contexts with zero ceremony.
//!
//! The same walk decides whether a lambda has effects
//! (`lambda_check.rs`): one rule for what "does nothing outside itself"
//! means, for a `calc` and for a function value alike.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{Block, Expr, FnDecl, Span, Stmt};
use corvid_resolve::{Binding, BuiltIn, DeclKind};

impl<'a> Checker<'a> {
    pub(super) fn check_fn(&mut self, f: &FnDecl) {
        self.bind_params(&f.params);
        let declared_ret = self.type_ref_to_type(&f.return_ty);
        let prev_ret = std::mem::replace(&mut self.current_return, Some(declared_ret));
        let prev_in_agent = std::mem::replace(&mut self.in_agent_body, true);
        self.untrusted_branch = None;
        let prev_saw_stream_output = std::mem::replace(&mut self.saw_stream_output, false);
        self.check_block(&f.body);
        self.current_return = prev_ret;
        self.in_agent_body = prev_in_agent;
        self.saw_stream_output = prev_saw_stream_output;

        let mut found = Vec::new();
        self.purity_findings_block(&f.body, &mut found);
        for (what, span) in found {
            self.errors.push(TypeError::new(
                TypeErrorKind::FnBodyNotPure { name: f.name.name.clone(), what },
                span,
            ));
        }
    }

    pub(super) fn purity_findings_block(&self, block: &Block, found: &mut Vec<(String, Span)>) {
        for stmt in &block.stmts {
            self.purity_findings_stmt(stmt, found);
        }
    }

    fn purity_findings_stmt(&self, stmt: &Stmt, found: &mut Vec<(String, Span)>) {
        match stmt {
            Stmt::Approve { span, .. } => found.push(("an `approve` gate".into(), *span)),
            Stmt::Yield { span, .. } => found.push(("a `yield` (fns are not streams)".into(), *span)),
            Stmt::Let { value, .. } => self.purity_findings_expr(value, found),
            Stmt::Assign { target, value, .. } => {
                self.purity_findings_expr(target, found);
                self.purity_findings_expr(value, found);
            }
            Stmt::Expr { expr, .. } => self.purity_findings_expr(expr, found),
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    self.purity_findings_expr(v, found);
                }
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                self.purity_findings_expr(cond, found);
                self.purity_findings_block(then_block, found);
                if let Some(e) = else_block {
                    self.purity_findings_block(e, found);
                }
            }
            Stmt::For { iter, body, .. } => {
                self.purity_findings_expr(iter, found);
                self.purity_findings_block(body, found);
            }
            Stmt::Atomic { body, .. } => self.purity_findings_block(body, found),
            Stmt::While { cond, body, .. } => {
                self.purity_findings_expr(cond, found);
                self.purity_findings_block(body, found);
            }
            Stmt::Destructure { value, .. } => self.purity_findings_expr(value, found),
            // A parallel block is inherently effectful (its arms
            // are tool/prompt/agent calls).
            Stmt::Parallel { span, .. } => found.push(("a `parallel:` block".into(), *span)),
            Stmt::Break { .. } | Stmt::Continue { .. } | Stmt::Pass { .. } => {}
        }
    }

    /// Each part of `expr` that does something outside the expression: a
    /// call of a tool, prompt, agent or fixture (by name, as a method or
    /// through an import), a question to a person, a database read or
    /// write, a Python call, or a `replay`. What it is, in words, and where.
    pub(super) fn purity_findings_expr(&self, expr: &Expr, found: &mut Vec<(String, Span)>) {
        match expr {
            Expr::Call { callee, args, span } => {
                // A query chain is reported once, at its outermost call.
                if let Some(query) = crate::table_ops::table_query_call(callee, args, self.file, self.symbols, self.bindings) {
                    found.push((
                        format!("a query of table `{}`, which reads the database", query.table.name().name),
                        *span,
                    ));
                    return;
                }
                if let Some((table, op)) = crate::table_call_target(callee, self.file, self.symbols, self.bindings) {
                    let action = if op.writes() { "writes" } else { "reads" };
                    found.push((
                        format!("a call to `{}.{}`, which {action} the database", table.name().name, op.name()),
                        *span,
                    ));
                }
                if let Some((import, function)) = crate::effects::python_call_target(
                    callee, self.file, self.symbols, self.bindings,
                ) {
                    found.push((format!("a call to Python function `{}.{}`", import.module, function.name.name), *span));
                }
                if let Expr::Ident { name, .. } = callee.as_ref() {
                    match self.bindings.get(&name.span) {
                        Some(Binding::Decl(def_id)) => {
                            let what = match self.symbols.get(*def_id).kind {
                                DeclKind::Tool => Some("tool"),
                                DeclKind::Prompt => Some("prompt"),
                                DeclKind::Agent if self.is_quiet_agent_call(*def_id) => None,
                                DeclKind::Agent => Some("agent"),
                                DeclKind::Fixture => Some("fixture"),
                                DeclKind::ImportedUse if !self.module_resolution
                                    .and_then(|modules| modules.lookup_imported_use(&name.name))
                                    .is_some_and(|target| matches!(target.export.kind, DeclKind::Fn | DeclKind::Type)) => Some("imported"),
                                _ => None,
                            };
                            if let Some(what) = what {
                                found.push((format!("a call to {what} `{}`", name.name), *span));
                            }
                        }
                        Some(Binding::BuiltIn(BuiltIn::Ask | BuiltIn::Choose)) => {
                            found.push((format!("`{}(...)` (human interaction)", name.name), *span));
                        }
                        _ => {}
                    }
                } else {
                    // A tool, prompt or agent declared in an `extend` block
                    // and called as a method, `account.drain()`: the
                    // checker resolved it while checking the body.
                    if let Some(def_id) = crate::effects::method_call_target(callee, &self.method_calls)
                        .filter(|def_id| !self.is_quiet_agent_call(*def_id))
                    {
                        let entry = self.symbols.get(def_id);
                        let kind = match entry.kind {
                            DeclKind::Tool => "tool",
                            DeclKind::Prompt => "prompt",
                            _ => "agent",
                        };
                        found.push((format!("a call to {kind} `{}` as a method", entry.name), *span));
                    }
                    if let Expr::FieldAccess { target, field, .. } = callee.as_ref() {
                        if let Expr::Ident { name, .. } = target.as_ref() {
                            let module_alias = matches!(self.bindings.get(&name.span),
                                Some(Binding::Decl(id)) if self.symbols.get(*id).kind == DeclKind::Import);
                            let member = self.module_resolution.map(|modules| modules.lookup_member(&name.name, &field.name));
                            if module_alias && matches!(member,
                                Some(corvid_resolve::ModuleLookup::Found { export, .. })
                                    if matches!(export.kind, DeclKind::Agent | DeclKind::Tool | DeclKind::Prompt | DeclKind::Fixture))
                            {
                                found.push((format!("a call to imported `{}.{}`", name.name, field.name), *span));
                            }
                        }
                    }
                    self.purity_findings_expr(callee, found);
                }
                for a in args {
                    self.purity_findings_expr(a, found);
                }
            }
            Expr::Replay { span, .. } => found.push(("a `replay` block (reads a trace)".into(), *span)),
            Expr::FieldAccess { target, .. } => self.purity_findings_expr(target, found),
            Expr::Index { target, index, .. } => {
                self.purity_findings_expr(target, found);
                self.purity_findings_expr(index, found);
            }
            Expr::BinOp { left, right, .. } => {
                self.purity_findings_expr(left, found);
                self.purity_findings_expr(right, found);
            }
            Expr::UnOp { operand, .. } => self.purity_findings_expr(operand, found),
            Expr::List { items, .. } => {
                for i in items {
                    self.purity_findings_expr(i, found);
                }
            }
            Expr::MapLiteral { entries, .. } => {
                for (k, v) in entries {
                    self.purity_findings_expr(k, found);
                    self.purity_findings_expr(v, found);
                }
            }
            Expr::StructLiteral { fields, spread, .. } => {
                for f in fields {
                    if let Some(v) = &f.value {
                        self.purity_findings_expr(v, found);
                    }
                }
                if let Some(s) = spread {
                    self.purity_findings_expr(s, found);
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.purity_findings_expr(scrutinee, found);
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        self.purity_findings_expr(g, found);
                    }
                    self.purity_findings_expr(&arm.body, found);
                }
            }
            Expr::Lambda { body, .. } => self.purity_findings_expr(body, found),
            Expr::ParallelFor { iterable, limit, body, .. } => {
                self.purity_findings_expr(iterable, found);
                self.purity_findings_expr(limit, found);
                self.purity_findings_expr(body, found);
            }
            Expr::TryPropagate { inner, .. } => self.purity_findings_expr(inner, found),
            Expr::TrustBoundary { inner: body, .. } => self.purity_findings_expr(body, found),
            Expr::TryRetry { body, fallback, .. } => {
                self.purity_findings_expr(body, found);
                if let Some(fallback) = fallback {
                    self.purity_findings_expr(fallback, found);
                }
            }
            Expr::Literal { .. } | Expr::Ident { .. } => {}
        }
    }
}
