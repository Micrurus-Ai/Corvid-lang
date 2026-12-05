//! `fn` pure-function checking (slice 45r).
//!
//! A `fn` body must be statically EFFECT-FREE: it may call other
//! `fn`s and pure builtins (constructors, `range`, the
//! builtin-method table), but no tools, prompts, agents, or
//! fixtures, no `approve`, no `ask`/`choose`, no `replay` blocks,
//! and no `yield`. That guarantee is what makes a `fn` callable
//! from `@deterministic` contexts with zero ceremony.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{Block, Expr, FnDecl, Stmt};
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

        self.walk_fn_purity_block(&f.name.name, &f.body);
    }

    fn fn_purity_violation(&mut self, fn_name: &str, what: &str, span: corvid_ast::Span) {
        self.errors.push(TypeError::new(
            TypeErrorKind::FnBodyNotPure {
                name: fn_name.to_string(),
                what: what.to_string(),
            },
            span,
        ));
    }

    fn walk_fn_purity_block(&mut self, fn_name: &str, block: &Block) {
        for stmt in &block.stmts {
            self.walk_fn_purity_stmt(fn_name, stmt);
        }
    }

    fn walk_fn_purity_stmt(&mut self, fn_name: &str, stmt: &Stmt) {
        match stmt {
            Stmt::Approve { span, .. } => {
                self.fn_purity_violation(fn_name, "an `approve` gate", *span);
            }
            Stmt::Yield { span, .. } => {
                self.fn_purity_violation(fn_name, "a `yield` (fns are not streams)", *span);
            }
            Stmt::Let { value, .. } => self.walk_fn_purity_expr(fn_name, value),
            Stmt::Assign { target, value, .. } => {
                self.walk_fn_purity_expr(fn_name, target);
                self.walk_fn_purity_expr(fn_name, value);
            }
            Stmt::Expr { expr, .. } => self.walk_fn_purity_expr(fn_name, expr),
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    self.walk_fn_purity_expr(fn_name, v);
                }
            }
            Stmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                self.walk_fn_purity_expr(fn_name, cond);
                self.walk_fn_purity_block(fn_name, then_block);
                if let Some(e) = else_block {
                    self.walk_fn_purity_block(fn_name, e);
                }
            }
            Stmt::For { iter, body, .. } => {
                self.walk_fn_purity_expr(fn_name, iter);
                self.walk_fn_purity_block(fn_name, body);
            }
            Stmt::Atomic { body, .. } => {
                self.walk_fn_purity_block(fn_name, body);
            }
            Stmt::While { cond, body, .. } => {
                self.walk_fn_purity_expr(fn_name, cond);
                self.walk_fn_purity_block(fn_name, body);
            }
            Stmt::Destructure { value, .. } => self.walk_fn_purity_expr(fn_name, value),
            // A parallel block is inherently effectful (its arms
            // are tool/prompt/agent calls).
            Stmt::Parallel { span, .. } => {
                self.fn_purity_violation(fn_name, "a `parallel:` block", *span);
            }
            Stmt::Break { .. } | Stmt::Continue { .. } | Stmt::Pass { .. } => {}
        }
    }

    fn walk_fn_purity_expr(&mut self, fn_name: &str, expr: &Expr) {
        match expr {
            Expr::Call { callee, args, span } => {
                // A query chain is reported once, at its outermost call.
                if let Some(query) = crate::table_ops::table_query_call(callee, args, self.file, self.symbols, self.bindings) {
                    self.fn_purity_violation(
                        fn_name,
                        &format!("a query of table `{}`, which reads the database", query.table.name().name),
                        *span,
                    );
                    return;
                }
                if let Some((table, op)) = crate::table_call_target(callee, self.file, self.symbols, self.bindings) {
                    let action = if op.writes() { "writes" } else { "reads" };
                    self.fn_purity_violation(
                        fn_name,
                        &format!("a call to `{}.{}`, which {action} the database", table.name().name, op.name()),
                        *span,
                    );
                }
                if let Some((import, function)) = crate::effects::python_call_target(
                    callee, self.file, self.symbols, self.bindings,
                ) {
                    self.fn_purity_violation(
                        fn_name, &format!("a call to Python function `{}.{}`", import.module, function.name.name), *span,
                    );
                }
                if let Expr::Ident { name, .. } = callee.as_ref() {
                    match self.bindings.get(&name.span) {
                        Some(Binding::Decl(def_id)) => {
                            let kind = self.symbols.get(*def_id).kind;
                            match kind {
                                DeclKind::Tool => self.fn_purity_violation(
                                    fn_name,
                                    &format!("a call to tool `{}`", name.name),
                                    *span,
                                ),
                                DeclKind::Prompt => self.fn_purity_violation(
                                    fn_name,
                                    &format!("a call to prompt `{}`", name.name),
                                    *span,
                                ),
                                DeclKind::Agent => self.fn_purity_violation(
                                    fn_name,
                                    &format!("a call to agent `{}`", name.name),
                                    *span,
                                ),
                                DeclKind::Fixture => self.fn_purity_violation(
                                    fn_name,
                                    &format!("a call to fixture `{}`", name.name),
                                    *span,
                                ),
                                DeclKind::ImportedUse if !self.module_resolution
                                    .and_then(|modules| modules.lookup_imported_use(&name.name))
                                    .is_some_and(|target| matches!(target.export.kind, DeclKind::Fn | DeclKind::Type)) => self.fn_purity_violation(
                                    fn_name,
                                    &format!("a call to imported `{}`", name.name),
                                    *span,
                                ),
                                _ => {}
                            }
                        }
                        Some(Binding::BuiltIn(BuiltIn::Ask | BuiltIn::Choose)) => {
                            self.fn_purity_violation(
                                fn_name,
                                &format!("`{}(...)` (human interaction)", name.name),
                                *span,
                            );
                        }
                        _ => {}
                    }
                } else {
                    if let Expr::FieldAccess { target, field, .. } = callee.as_ref() {
                        if let Expr::Ident { name, .. } = target.as_ref() {
                            let module_alias = matches!(self.bindings.get(&name.span),
                                Some(Binding::Decl(id)) if self.symbols.get(*id).kind == DeclKind::Import);
                            let member = self.module_resolution.map(|modules| modules.lookup_member(&name.name, &field.name));
                            if module_alias && matches!(member,
                                Some(corvid_resolve::ModuleLookup::Found { export, .. })
                                    if matches!(export.kind, DeclKind::Agent | DeclKind::Tool | DeclKind::Prompt | DeclKind::Fixture))
                            {
                                self.fn_purity_violation(fn_name, &format!("a call to imported `{}.{}`", name.name, field.name), *span);
                            }
                        }
                    }
                    self.walk_fn_purity_expr(fn_name, callee);
                }
                for a in args {
                    self.walk_fn_purity_expr(fn_name, a);
                }
            }
            Expr::Replay { span, .. } => {
                self.fn_purity_violation(fn_name, "a `replay` block (reads a trace)", *span);
            }
            Expr::FieldAccess { target, .. } => self.walk_fn_purity_expr(fn_name, target),
            Expr::Index { target, index, .. } => {
                self.walk_fn_purity_expr(fn_name, target);
                self.walk_fn_purity_expr(fn_name, index);
            }
            Expr::BinOp { left, right, .. } => {
                self.walk_fn_purity_expr(fn_name, left);
                self.walk_fn_purity_expr(fn_name, right);
            }
            Expr::UnOp { operand, .. } => self.walk_fn_purity_expr(fn_name, operand),
            Expr::List { items, .. } => {
                for i in items {
                    self.walk_fn_purity_expr(fn_name, i);
                }
            }
            Expr::MapLiteral { entries, .. } => {
                for (k, v) in entries {
                    self.walk_fn_purity_expr(fn_name, k);
                    self.walk_fn_purity_expr(fn_name, v);
                }
            }
            Expr::StructLiteral { fields, spread, .. } => {
                for f in fields {
                    if let Some(v) = &f.value {
                        self.walk_fn_purity_expr(fn_name, v);
                    }
                }
                if let Some(s) = spread {
                    self.walk_fn_purity_expr(fn_name, s);
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.walk_fn_purity_expr(fn_name, scrutinee);
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        self.walk_fn_purity_expr(fn_name, g);
                    }
                    self.walk_fn_purity_expr(fn_name, &arm.body);
                }
            }
            Expr::Lambda { body, .. } => self.walk_fn_purity_expr(fn_name, body),
            Expr::ParallelFor { iterable, limit, body, .. } => {
                self.walk_fn_purity_expr(fn_name, iterable);
                self.walk_fn_purity_expr(fn_name, limit);
                self.walk_fn_purity_expr(fn_name, body);
            }
            Expr::TryPropagate { inner, .. } => self.walk_fn_purity_expr(fn_name, inner),
            Expr::TrustBoundary { inner: body, .. } => self.walk_fn_purity_expr(fn_name, body),
            Expr::TryRetry { body, fallback, .. } => {
                self.walk_fn_purity_expr(fn_name, body);
                if let Some(fallback) = fallback {
                    self.walk_fn_purity_expr(fn_name, fallback);
                }
            }
            Expr::Literal { .. } | Expr::Ident { .. } => {}
        }
    }
}
