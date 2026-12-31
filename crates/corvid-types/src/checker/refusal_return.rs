//! `return status 422 <page>` (docs/proposals/html-refusal-status.md): a
//! route that answers `html` refuses a request with a status of its own and
//! the page that says why. The status is a refusal, 400 through 499, and
//! only such a route sends one. A refusal page stays where it is, so a
//! `std:ui` `redirect_page` called straight after the status is refused
//! here; a page that moves on and is built some other way is refused by
//! the servers when it is sent (`corvid_runtime::page_answer`).

use super::import_call::is_std_ui;
use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::{Expr, ReturnStatus, Span};

impl<'a> Checker<'a> {
    pub(super) fn check_refusal_return(&mut self, status: ReturnStatus, page: Option<&Expr>, span: Span) {
        // The page is checked as any expression is, so a mistake inside it
        // is still found, whatever else is wrong.
        let got = page.map(|page| self.check_expr_as(page, Some(&Type::String)));
        if !self.answers_page {
            self.errors.push(TypeError::new(TypeErrorKind::RefusalOutsidePage, status.span));
            return;
        }
        if status.refusal().is_none() {
            self.errors.push(TypeError::new(TypeErrorKind::RefusalStatusOutOfRange { code: status.code }, status.span));
        } else if let Some((page, callee)) = page.and_then(|page| Some((page, self.redirect_page_call(page)?))) {
            self.errors.push(TypeError::new(TypeErrorKind::RefusalPageMovesOn { code: status.code, callee }, page.span()));
        }
        // The page goes out as text, whatever its source or its confidence:
        // the same step an ordinary `return` of a page records.
        if let (Some(got), Some(page)) = (&got, page) {
            self.record_if_grounded_coercion(got, &Type::String, page.span());
        }
        match got {
            Some(got) if !got.is_assignable_to(&Type::String) => {
                self.errors.push(TypeError::new(TypeErrorKind::RefusalPageNotText { got: self.type_name(&got) }, page.map_or(span, Expr::span)));
            }
            _ => {}
        }
    }

    /// The callee as written, when `page` calls `std:ui`'s `redirect_page`
    /// under whatever name the import gives it. Read from the call the
    /// checker already resolved, so a function of the program's own with
    /// that name is not one.
    fn redirect_page_call(&self, page: &Expr) -> Option<String> {
        let Expr::Call { callee, .. } = page else { return None };
        let target = self.imported_calls.get(&callee.span())?;
        if target.name != "redirect_page" || !is_std_ui(std::path::Path::new(&target.module_path)) {
            return None;
        }
        Some(match callee.as_ref() {
            Expr::FieldAccess { target: alias, field, .. } => match alias.as_ref() {
                Expr::Ident { name: alias, .. } => format!("{}.{}", alias.name, field.name),
                _ => field.name.clone(),
            },
            Expr::Ident { name, .. } => name.name.clone(),
            _ => target.name.clone(),
        })
    }
}
