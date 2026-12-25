//! Lambda expression checking (slice 45j).
//!
//! `fn (x) -> expr` is checked CONTEXTUALLY: when the expected type
//! at the use site is a function type (a function-type annotation,
//! a builtin-method parameter like `map`'s, or a callable local's
//! parameter), unannotated lambda parameters take their types from
//! it and the body is checked against its return type. Explicit
//! annotations win over context. With no context at all,
//! unannotated parameters are `Unknown` (lenient) — annotate to opt
//! into strict checking.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Effect, Expr, LambdaParam, Span};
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

        let mut param_tys = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() {
            let ty = match &p.ty {
                Some(tr) => self.type_ref_to_type(tr),
                None => expected_fn
                    .as_ref()
                    .and_then(|(eps, _)| eps.get(i).cloned())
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
}
