//! Lambda expression checking (slice 45j).
//!
//! `fn (x) -> expr` is checked CONTEXTUALLY: when the expected type
//! at the use site is a function type (a function-type annotation,
//! a builtin-method parameter like `map`'s, or a callable local's
//! parameter), unannotated lambda parameters take their types from
//! it and the body is checked against its return type. Explicit
//! annotations win over context.
//!
//! A lambda bound to a name, `f = fn (n) -> n * 2`, has no context where
//! it is written, so its parameters take their types from how the same
//! body calls it: `f(2)` makes `n` an `Int`. The types are read from what
//! is known before the call is checked (a literal, a local with the
//! type the checker gives it at the call, or a call of an `agent` or a
//! `calc`, `f(greeting())`, with its declared answer), and only when every call
//! agrees. A local bound after the lambda and before its first use,
//! `word = "b"` between `f = fn (s) -> s` and `f(word)`, counts: the
//! lambda is checked just before that first use. A local bound again
//! between where the types are read and the call counts for nothing,
//! never its earlier type. With none of these, unannotated parameters are
//! `Unknown` (lenient) — annotate to opt into strict checking.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Effect, Expr, Ident, LambdaParam, Literal, Span, Stmt, UnaryOp};
use corvid_resolve::{Binding, LocalId};
use std::collections::HashSet;

impl<'a> Checker<'a> {
    pub(super) fn check_lambda(
        &mut self,
        params: &[LambdaParam],
        body: &Expr,
        span: Span,
        expected: Option<&Type>,
    ) -> Type {
        let expected_fn = match expected {
            Some(Type::Function { params, ret, .. }) => Some((params.clone(), (**ret).clone())),
            _ => None,
        };

        if let Some((eps, _)) = &expected_fn {
            if eps.len() != params.len() {
                self.errors.push(TypeError::new(
                    TypeErrorKind::ArityMismatch {
                        callee: "lambda".into(),
                        expected: eps.len(),
                        got: params.len(),
                    },
                    span,
                ));
            }
        }

        // Bound to a name with no context: the types its calls give.
        let from_calls = match expected_fn {
            None => self.bound_lambda_params.remove(&span),
            Some(_) => None,
        };

        let mut param_tys = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() {
            let ty = match &p.ty {
                Some(tr) => self.type_ref_to_type(tr),
                None => expected_fn
                    .as_ref()
                    .and_then(|(eps, _)| eps.get(i).cloned())
                    .or_else(|| from_calls.as_ref().and_then(|tys| tys.get(i).cloned().flatten()))
                    .unwrap_or(Type::Unknown),
            };
            if let Some(Binding::Local(lid)) = self.bindings.get(&p.name.span).cloned() {
                self.local_types.insert(lid, ty.clone());
            }
            param_tys.push(ty);
        }

        let outer_calls_value = std::mem::replace(&mut self.calls_value_with_effects, false);
        let ret_ty = match &expected_fn {
            Some((_, expected_ret)) if !matches!(expected_ret, Type::Unknown) => {
                let body_ty = self.check_expr_as(body, Some(expected_ret));
                if !body_ty.is_assignable_to(expected_ret) {
                    self.errors.push(TypeError::new(
                        self.mismatch(&expected_ret, &body_ty, "lambda body".into()),
                        body.span(),
                    ));
                }
                self.record_if_grounded_coercion(&body_ty, expected_ret, body.span());
                expected_ret.clone()
            }
            _ => self.check_expr(body),
        };

        // Whether the lambda does something outside itself. A lambda
        // around this one that calls a value with effects is read as
        // doing so too, though it may only build this one: the safe side.
        let calls_value = self.calls_value_with_effects;
        self.calls_value_with_effects = outer_calls_value || calls_value;
        let mut has_effects = false;
        if let Some((what, at)) = self.lambda_effects(body, calls_value) {
            match expected {
                // Written where a function type takes it, `guarded(fn (x)
                // -> drain(x))`: said here, naming the call, and the lambda
                // read as fitting so the same refusal is not said twice.
                Some(Type::Function { has_effects: false, .. }) => {
                    let expected_name = self.type_name(expected.expect("matched"));
                    self.errors.push(TypeError::new(
                        TypeErrorKind::FunctionValueHasEffects { expected: expected_name, context: String::new(), what: Some(what) },
                        at,
                    ));
                }
                _ => has_effects = true,
            }
        }

        Type::Function {
            params: param_tys,
            ret: Box::new(ret_ty),
            effect: Effect::Safe,
            has_effects,
        }
    }

    /// Before `stmt` is checked: when it binds a lambda with a parameter
    /// written without its type, `f = fn (n) -> lookup(n)`, the types the
    /// calls of `f` in `rest` (the statements after it in the same block)
    /// give each parameter. A parameter gets a type only when every call
    /// gives it the same one, from what is known before the call is
    /// checked: a literal or a local already bound.
    pub(super) fn note_bound_lambda_params(&mut self, stmt: &Stmt, rest: &[Stmt]) {
        let Some((bound, params, _, span)) = self.unwritten_bound_lambda(stmt) else { return };
        let calls = self.calls_of(bound, rest);
        let Some(first) = rest.first() else { return };
        if calls.is_empty() {
            return;
        }
        let from = first.span().start;
        let uses = names_used(rest);
        let mut inferred: Vec<Option<Type>> = Vec::with_capacity(params.len());
        'params: for i in 0..params.len() {
            let mut agreed: Option<Type> = None;
            for (args, at) in &calls {
                let ty = match args.get(i) {
                    Some(arg) => self.type_known_before_checking(arg, from, *at, &uses),
                    None => None,
                };
                match (ty, &agreed) {
                    (None, _) => {
                        inferred.push(None);
                        continue 'params;
                    }
                    (Some(ty), Some(seen)) if *seen != ty => {
                        inferred.push(None);
                        continue 'params;
                    }
                    (Some(ty), _) => agreed = Some(ty),
                }
            }
            inferred.push(agreed);
        }
        if inferred.iter().any(Option::is_some) {
            self.bound_lambda_params.insert(span, inferred);
        }
    }

    /// When `stmt` binds a lambda whose parameter types a local bound in
    /// the statements after it gives, `loud = fn (text) -> text + mark`,
    /// `word = "b"`, `loud(word)`: how many of `rest` are checked before
    /// it, so its calls are read with those locals' types as the checker
    /// has them there. `None` checks it where it is written.
    ///
    /// It waits only past plain bindings, `name = value`, that rebind
    /// nothing its body names, and only when its body names no `Weak`
    /// value, so its body means the same where it is checked as where it
    /// is written. It is checked before the first statement that names it.
    pub(super) fn bound_lambda_waits(&self, stmt: &Stmt, rest: &[Stmt]) -> Option<usize> {
        let (bound, _, body, _) = self.unwritten_bound_lambda(stmt)?;
        let wait = rest.iter().position(|later| self.names_local(later, bound))?;
        if wait == 0 || !rest[..wait].iter().all(|later| matches!(later, Stmt::Let { .. })) {
            return None;
        }
        let (from, to) = (rest[0].span().start, rest[wait].span().start);
        let uses = names_used(rest);
        let bound_meanwhile = |id: LocalId| self.bound_between(id, from, to, &uses);
        let helps = self.calls_of(bound, &rest[wait..]).iter().any(|(args, _)| {
            args.iter().any(|arg| local_of(arg).and_then(|n| self.local_id(n)).is_some_and(bound_meanwhile))
        });
        if !helps {
            return None;
        }
        let mut same_meaning = true;
        corvid_ast::visit::walk_expr(body, &mut |expr| {
            if let Some(id) = local_of(expr).and_then(|n| self.local_id(n)) {
                if bound_meanwhile(id) || matches!(self.local_types.get(&id), Some(Type::Weak(..))) {
                    same_meaning = false;
                }
            }
        });
        same_meaning.then_some(wait)
    }

    /// The local `stmt` binds a lambda to, the lambda's parameters, body
    /// and span, when the lambda has a parameter written without its type
    /// and the binding has no type written.
    fn unwritten_bound_lambda<'s>(&self, stmt: &'s Stmt) -> Option<(LocalId, &'s [LambdaParam], &'s Expr, Span)> {
        let Stmt::Let { name, ty: None, value, .. } = stmt else { return None };
        let Expr::Lambda { params, body, span, .. } = value else { return None };
        if params.iter().all(|p| p.ty.is_some()) {
            return None;
        }
        let bound = self.local_id(name)?;
        Some((bound, params, body, *span))
    }

    /// Every call of the local `bound` in `stmts`: its arguments and where
    /// it starts.
    fn calls_of<'s>(&self, bound: LocalId, stmts: &'s [Stmt]) -> Vec<(&'s [Expr], usize)> {
        let mut calls = Vec::new();
        for stmt in stmts {
            corvid_ast::visit::walk_stmt(stmt, &mut |_| {}, &mut |expr| {
                if let Expr::Call { callee, args, span } = expr {
                    if local_of(callee).and_then(|n| self.local_id(n)) == Some(bound) {
                        calls.push((args.as_slice(), span.start));
                    }
                }
            });
        }
        calls
    }

    /// Whether `stmt` names the local `id`, binding or reading it.
    fn names_local(&self, stmt: &Stmt, id: LocalId) -> bool {
        let range = stmt.span();
        self.bindings.iter().any(|(at, binding)| {
            matches!(binding, Binding::Local(named) if *named == id) && at.start >= range.start && at.start < range.end
        })
    }

    /// Whether the local `id` is bound, by `name = value`, a loop or any
    /// other binding, between the offsets `from` and `to`. `uses` holds
    /// where names are read, so what is left of the resolver's names there
    /// is where they are bound.
    fn bound_between(&self, id: LocalId, from: usize, to: usize, uses: &HashSet<Span>) -> bool {
        self.bindings.iter().any(|(at, binding)| {
            matches!(binding, Binding::Local(named) if *named == id) && at.start >= from && at.start < to && !uses.contains(at)
        })
    }

    fn local_id(&self, name: &Ident) -> Option<LocalId> {
        match self.bindings.get(&name.span) {
            Some(Binding::Local(id)) => Some(*id),
            _ => None,
        }
    }

    /// The type of `arg`, a call's argument starting before the offset
    /// `at`, when it is known before `arg` is checked: a literal, a
    /// negated number, or a local the checker has typed and that nothing
    /// binds again between `from` and the call, so its type at the call
    /// is the one it has now, or a call of an `agent` or a `calc`, whose
    /// type is its declared answer whatever its arguments are
    /// (`call_type_known_without_its_arguments`, the type the call is
    /// checked to have). `None` otherwise.
    fn type_known_before_checking(&mut self, arg: &Expr, from: usize, at: usize, uses: &HashSet<Span>) -> Option<Type> {
        let ty = match arg {
            Expr::Literal { value, .. } => match value {
                Literal::Int(_) => Type::Int,
                Literal::Float { .. } => Type::Float,
                Literal::String(_) => Type::String,
                Literal::Bool(_) => Type::Bool,
                Literal::Nothing | Literal::Duration { .. } => return None,
            },
            Expr::UnOp { op: UnaryOp::Neg, operand, .. } => match self.type_known_before_checking(operand, from, at, uses)? {
                number @ (Type::Int | Type::Float) => number,
                _ => return None,
            },
            Expr::Ident { name, .. } => {
                let id = self.local_id(name)?;
                if self.bound_between(id, from, at, uses) {
                    return None;
                }
                self.local_types.get(&id)?.clone()
            }
            Expr::Call { callee, .. } => match &**callee {
                Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                    Some(Binding::Decl(def_id)) => {
                        let def_id = *def_id;
                        self.call_type_known_without_its_arguments(def_id)?
                    }
                    _ => return None,
                },
                _ => return None,
            },
            _ => return None,
        };
        (!ty.did_not_resolve()).then_some(ty)
    }
}

fn local_of(expr: &Expr) -> Option<&Ident> {
    match expr {
        Expr::Ident { name, .. } => Some(name),
        Expr::UnOp { op: UnaryOp::Neg, operand, .. } => local_of(operand),
        _ => None,
    }
}

/// Where `stmts` read a name, keyed as the resolver keys it.
fn names_used(stmts: &[Stmt]) -> HashSet<Span> {
    let mut uses = HashSet::new();
    for stmt in stmts {
        corvid_ast::visit::walk_stmt(stmt, &mut |_| {}, &mut |expr| {
            if let Expr::Ident { name, .. } = expr {
                uses.insert(name.span);
            }
        });
    }
    uses
}
