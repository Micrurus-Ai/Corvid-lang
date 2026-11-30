//! Checking a dynamic fan-out (B46): `parallel for doc in docs, at most 8:`
//! and its one-expression body.
//!
//! - The list is a `List`; each item has its element type.
//! - The limit is an `Int`, from 1 to 256 when it is written as a number.
//!   A name is checked when the statement runs, where its value is known.
//! - The value is a `List` of the body's type, in the input's order.
//!
//! Its cost (`effects/cost.rs`) is a loop's, and an `atomic:` block refuses
//! it (`tables.rs`).

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Expr, Ident, Literal, Span};
use corvid_resolve::Binding;

/// The most items a fan-out may run at once.
pub const FAN_OUT_MAX_LIMIT: i64 = 256;

impl<'a> Checker<'a> {
    pub(super) fn check_parallel_for(
        &mut self,
        var: &Ident,
        iterable: &Expr,
        limit: &Expr,
        body: &Expr,
        expected: Option<&Type>,
    ) -> Type {
        let list_ty = self.check_expr(iterable);
        let item_ty = match &list_ty {
            Type::List(item) => (**item).clone(),
            Type::Unknown => Type::Unknown,
            other => {
                self.errors.push(TypeError::new(
                    TypeErrorKind::FanOutList { got: self.type_name(&other) },
                    iterable.span(),
                ));
                Type::Unknown
            }
        };
        if let Some(Binding::Local(local_id)) = self.bindings.get(&var.span) {
            self.local_types.insert(*local_id, item_ty);
        }
        self.check_fan_out_limit(limit);
        let item_expected = match expected {
            Some(Type::List(item)) => Some((**item).clone()),
            _ => None,
        };
        let body_ty = self.check_expr_as(body, item_expected.as_ref());
        Type::List(Box::new(body_ty))
    }

    fn check_fan_out_limit(&mut self, limit: &Expr) {
        let refuse = |problem: String, span: Span| TypeError::new(TypeErrorKind::FanOutLimit { problem }, span);
        if let Expr::Literal { value: Literal::Int(n), span } = limit {
            if !(1..=FAN_OUT_MAX_LIMIT).contains(n) {
                self.errors.push(refuse(format!("is {n}, outside 1 to {FAN_OUT_MAX_LIMIT}"), *span));
            }
            return;
        }
        match self.check_expr(limit) {
            Type::Int | Type::Unknown => {}
            other => self.errors.push(refuse(format!("is a `{}`, not an `Int`", self.type_name(&other)), limit.span())),
        }
    }
}
