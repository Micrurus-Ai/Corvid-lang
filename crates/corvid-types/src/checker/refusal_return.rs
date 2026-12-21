//! `return status 422 <page>` (docs/proposals/html-refusal-status.md): a
//! route that answers `html` refuses a request with a status of its own and
//! the page that says why. The status is a refusal, 400 through 499, and
//! only such a route sends one.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Expr, ReturnStatus, Span};

impl<'a> Checker<'a> {
    pub(super) fn check_refusal_return(&mut self, status: ReturnStatus, page: Option<&Expr>, span: Span) {
        // The page is checked as any expression is, so a mistake inside it
        // is still found, whatever else is wrong.
        let got = page.map(|page| self.check_expr_as(page, Some(&Type::String)));        if !self.answers_page {
            self.errors.push(TypeError::new(TypeErrorKind::RefusalOutsidePage, status.span));
            return;
        }
        if status.refusal().is_none() {
            self.errors.push(TypeError::new(TypeErrorKind::RefusalStatusOutOfRange { code: status.code }, status.span));
        }
        match got {
            Some(got) if !got.is_assignable_to(&Type::String) => {
                self.errors.push(TypeError::new(TypeErrorKind::RefusalPageNotText { got: self.type_name(&got) }, page.map_or(span, Expr::span)));
            }
            _ => {}
        }
    }
}
