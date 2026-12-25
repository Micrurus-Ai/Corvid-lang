//! The status an action, or a route that answers `json`, is answered with
//! when it returns an error.
//!
//! An action declared `-> Result<T, E>` (or a route declared
//! `-> json Result<T, E>`) that returns `Err(...)` ran, and refused. Its
//! answer used to be `200 OK` with the error as the body, so
//! every caller that goes by the status (a browser's `fetch`, a retry
//! rule, a monitor) recorded a success. The status now says what happened,
//! and the body is the same value as before.
//!
//! The rule reads the action's declared error type, which the compiler
//! knows, so an author writes nothing. It lives here, beside the
//! application contract, so that every server that answers an action gives
//! the same status, and the contract publishes that status
//! (`returned_error_status`) for OpenAPI and every generated client to
//! read. `corvid_runtime::action_status` is this module.

use corvid_types::Type;

/// The action's own rule refused a request that was well formed.
pub const REFUSED: u16 = 422;

/// The stored row had moved on: `Changed`, `Deleted` or `Taken`.
pub const CONFLICT: u16 = 409;

/// The status for a returned `Err`, from the type the action declares it
/// returns. `None` when that type is not a `Result`, so no `Err` can be
/// returned and there is nothing to decide.
pub fn of_returned_error(declared_return: &Type) -> Option<u16> {
    let Type::Result(_, error) = bare(declared_return) else { return None };
    Some(match bare(error) {
        Type::Conflict(..) => CONFLICT,
        _ => REFUSED,
    })
}

/// Whether `status` is one a returned error is answered with. A caller
/// that reads a typed `Err` from the body does so for these.
pub fn is_of_a_returned_error(status: u16) -> bool {
    status == REFUSED || status == CONFLICT
}

/// The type under any marks that say where a value came from.
fn bare(ty: &Type) -> &Type {
    match ty {
        Type::Tainted(inner) | Type::Uncertain(inner) | Type::Grounded(inner) => bare(inner),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::{is_of_a_returned_error, of_returned_error, CONFLICT, REFUSED};
    use corvid_types::Type;

    fn result(error: Type) -> Type {
        Type::Result(Box::new(Type::Int), Box::new(error))
    }

    #[test]
    fn an_error_of_the_actions_own_is_refused() {
        assert_eq!(of_returned_error(&result(Type::String)), Some(REFUSED));
        assert_eq!(REFUSED, 422);
    }

    #[test]
    fn a_conflict_is_a_conflict() {
        let conflict = Type::Conflict(Box::new(Type::Int), corvid_types::ConflictCases::ALL);
        assert_eq!(of_returned_error(&result(conflict)), Some(CONFLICT));
    }

    #[test]
    fn an_action_that_cannot_return_an_error_has_no_such_status() {
        assert_eq!(of_returned_error(&Type::String), None);
        assert_eq!(of_returned_error(&Type::Option(Box::new(Type::Int))), None);
    }

    #[test]
    fn the_marks_on_a_type_do_not_change_the_status() {
        assert_eq!(of_returned_error(&Type::Grounded(Box::new(result(Type::String)))), Some(REFUSED));
    }

    #[test]
    fn the_two_statuses_are_known_to_a_caller() {
        assert!(is_of_a_returned_error(REFUSED) && is_of_a_returned_error(CONFLICT));
        assert!(!is_of_a_returned_error(200) && !is_of_a_returned_error(400) && !is_of_a_returned_error(403));
        assert_eq!(CONFLICT, 409);
    }
}
