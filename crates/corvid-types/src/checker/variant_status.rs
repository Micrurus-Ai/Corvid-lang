//! `@status(code)` on an error variant. A case may name a status from
//! `400` to `599`, other than `401` and `407`; any other is refused
//! (E0749). No server answers a returned error with it yet: both answer
//! every returned error the same way, so the checker says so where the
//! attribute is written (W0703) and the author is never left believing
//! their API answers `404`.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use corvid_ast::TypeDecl;

/// The status both servers answer a returned error of a type the program
/// declares. Only a `Conflict` is answered otherwise (`409`), and a
/// program's own type is never one. This is a copy of
/// `action_status::REFUSED`, which this crate cannot call because that
/// crate depends on this one; `corvid-runtime`'s test
/// `the_warning_names_the_status_a_returned_error_is_answered_with` fails
/// the moment the two differ.
pub const STATUS_OF_A_RETURNED_ERROR: u16 = 422;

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
            let at = variant.status_span.unwrap_or(variant.span);
            if !a_case_may_name(status) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::VariantStatusNotAllowed {
                        type_name: decl.name.name.clone(),
                        variant: variant.name.name.clone(),
                        status,
                    },
                    at,
                ));
                continue;
            }
            self.warnings.push(TypeWarning::new(
                TypeWarningKind::VariantStatusNotAnswered {
                    type_name: decl.name.name.clone(),
                    variant: variant.name.name.clone(),
                    status,
                    answered: STATUS_OF_A_RETURNED_ERROR,
                },
                at,
            ));
        }
    }
}
