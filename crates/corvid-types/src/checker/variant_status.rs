//! `@status(code)` on an error variant. No server answers a returned error
//! with it yet: both answer every returned error the same way, so the
//! checker says so where the attribute is written (W0703) and the author
//! is never left believing their API answers `404`.

use super::Checker;
use crate::errors::{TypeWarning, TypeWarningKind};
use corvid_ast::TypeDecl;

/// The status both servers answer a returned error of a type the program
/// declares. Only a `Conflict` is answered otherwise (`409`), and a
/// program's own type is never one. This is a copy of
/// `action_status::REFUSED`, which this crate cannot call because that
/// crate depends on this one; `corvid-runtime`'s test
/// `the_warning_names_the_status_a_returned_error_is_answered_with` fails
/// the moment the two differ.
pub const STATUS_OF_A_RETURNED_ERROR: u16 = 422;

impl<'a> Checker<'a> {
    pub(super) fn check_variant_statuses(&mut self, decl: &TypeDecl) {
        for variant in &decl.variants {
            let Some(status) = variant.status else { continue };
            self.warnings.push(TypeWarning::new(
                TypeWarningKind::VariantStatusNotAnswered {
                    type_name: decl.name.name.clone(),
                    variant: variant.name.name.clone(),
                    status,
                    answered: STATUS_OF_A_RETURNED_ERROR,
                },
                variant.status_span.unwrap_or(variant.span),
            ));
        }
    }
}
