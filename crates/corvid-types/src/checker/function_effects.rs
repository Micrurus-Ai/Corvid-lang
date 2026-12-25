//! Whether a function value does something outside itself, and the
//! refusal when one that does would go where a function type promises it
//! does not.
//!
//! A lambda's calls count toward the agent where the lambda is written.
//! Called anywhere else, an `@trust(autonomous)` or `@budget` agent, or a
//! `calc`, would run them unseen. So a function type the source writes,
//! `(Int) -> Int`, takes only a function that computes its result, and a
//! lambda that calls a tool, prompt or agent, asks a person or uses the
//! database cannot be passed, stored or returned through one. A built-in
//! method's function parameter (`map`, `filter`) still takes it: the method
//! calls it where the call is written, where its effects already count.

use super::Checker;
use crate::errors::TypeErrorKind;
use crate::types::Type;
use corvid_ast::{Expr, Span};

impl<'a> Checker<'a> {
    /// The error for a value of type `got` where `expected` is required:
    /// the plain type mismatch, or, when only a function value's effects
    /// keep it from fitting, a sentence that says so.
    pub(super) fn mismatch(&self, expected: &Type, got: &Type, context: String) -> TypeErrorKind {
        if self.only_effects_differ(expected, got) {
            return TypeErrorKind::FunctionValueHasEffects {
                expected: self.type_name(expected),
                context,
                what: None,
            };
        }
        TypeErrorKind::TypeMismatch {
            expected: self.type_name(expected),
            got: self.type_name(got),
            context,
        }
    }

    /// Whether `got` would fit `expected` but for a function value in it
    /// that has effects.
    pub(super) fn only_effects_differ(&self, expected: &Type, got: &Type) -> bool {
        got.holds_function_with_effects()
            && !got.is_assignable_to(expected)
            && got.without_function_effects().is_assignable_to(expected)
    }

    /// Whether the lambda whose `body` was just checked has effects, and
    /// the first thing it does outside itself. `calls_value` is whether
    /// checking the body called a function value that has effects.
    pub(super) fn lambda_effects(&self, body: &Expr, calls_value: bool) -> Option<(String, Span)> {
        let mut found = Vec::new();
        self.purity_findings_expr(body, &mut found);
        match found.into_iter().next() {
            Some(first) => Some(first),
            None if calls_value => Some(("a call to a function value that has effects".into(), body.span())),
            None => None,
        }
    }
}
