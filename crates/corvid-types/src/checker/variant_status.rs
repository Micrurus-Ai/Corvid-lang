//! `@status(code)` on a case of an error type: the status both servers
//! answer a returned error of that case with. A case may name a status
//! from `400` to `599`, other than `401` and `407`; any other is refused
//! (E0749).

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::TypeDecl;

/// Whether a case of an error type may be answered with `status`. A
/// returned error ran and was refused, so it is never a success or a
/// redirect; `401` and `407` need a challenge header the program does not
/// write. A `5xx` is allowed: an author's error can mean a service it
/// depends on is down.
pub fn a_case_may_name(status: u64) -> bool {
    (400..=599).contains(&status) && status != 401 && status != 407
}

impl<'a> Checker<'a> {
    pub(super) fn check_variant_statuses(&mut self, decl: &TypeDecl) {
        for variant in &decl.variants {
            let Some(status) = variant.status else { continue };
            if !a_case_may_name(status) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::VariantStatusNotAllowed {
                        type_name: decl.name.name.clone(),
                        variant: variant.name.name.clone(),
                        status,
                    },
                    variant.status_span.unwrap_or(variant.span),
                ));
            }
        }
    }
}
