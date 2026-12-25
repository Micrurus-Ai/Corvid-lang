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
//! is known before the call is checked (a literal, or a local already
//! bound), and only when every call agrees. With neither, unannotated
//! parameters are `Unknown` (lenient) — annotate to opt into strict
//! checking.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Effect, Expr, LambdaParam, Literal, Span, Stmt, UnaryOp};
use corvid_resolve::Binding;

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
        let Stmt::Let { name, ty: None, value, .. } = stmt else { return };
        let Expr::Lambda { params, span, .. } = value else { return };
        if params.iter().all(|p| p.ty.is_some()) {
            return;
        }
        let Some(Binding::Local(bound)) = self.bindings.get(&name.span).cloned() else { return };
        let mut calls: Vec<&[Expr]> = Vec::new();
        for later in rest {
            corvid_ast::visit::walk_stmt(later, &mut |_| {}, &mut |expr| {
                if let Expr::Call { callee, args, .. } = expr {
                    if let Expr::Ident { name, .. } = callee.as_ref() {
                        if matches!(self.bindings.get(&name.span), Some(Binding::Local(id)) if *id == bound) {
                            calls.push(args);
                        }
                    }
                }
            });
        }
        if calls.is_empty() {
            return;
        }
        let inferred: Vec<Option<Type>> = (0..params.len())
            .map(|i| {
                let mut agreed: Option<Type> = None;
                for args in &calls {
                    let ty = args.get(i).and_then(|arg| self.type_known_before_checking(arg))?;
                    match &agreed {
                        Some(seen) if *seen != ty => return None,
                        _ => agreed = Some(ty),
                    }
                }
                agreed
            })
            .collect();
        if inferred.iter().any(Option::is_some) {
            self.bound_lambda_params.insert(*span, inferred);
        }
    }

    /// The type of `arg`, when it is known before `arg` is checked: a
    /// literal, a negated number, or a local already bound with a known
    /// type. `None` otherwise.
    fn type_known_before_checking(&self, arg: &Expr) -> Option<Type> {
        let ty = match arg {
            Expr::Literal { value, .. } => match value {
                Literal::Int(_) => Type::Int,
                Literal::Float { .. } => Type::Float,
                Literal::String(_) => Type::String,
                Literal::Bool(_) => Type::Bool,
                Literal::Nothing | Literal::Duration { .. } => return None,
            },
            Expr::UnOp { op: UnaryOp::Neg, operand, .. } => match self.type_known_before_checking(operand)? {
                number @ (Type::Int | Type::Float) => number,
                _ => return None,
            },
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Local(id)) => self.local_types.get(id)?.clone(),
                _ => return None,
            },
            _ => return None,
        };
        (!ty.did_not_resolve()).then_some(ty)
    }
}
