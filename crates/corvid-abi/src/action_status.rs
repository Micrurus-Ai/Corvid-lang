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

use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::{BTreeMap, BTreeSet};

/// The action's own rule refused a request that was well formed.
pub const REFUSED: u16 = 422;

/// The stored row had moved on: `Changed`, `Deleted` or `Taken`.
pub const CONFLICT: u16 = 409;

/// What a returned `Err` of a declared type is answered with. A built
/// server carries it in its route table, so it is written as JSON.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReturnedErrorStatus {
    /// The status of a case with no `@status`, and of an error type with
    /// no cases: `422`, or `409` for a `Conflict`.
    pub status: u16,
    /// Each case that names its own status with `@status(code)`, by the
    /// case's name. Empty when no case names one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_case: BTreeMap<String, u16>,
}

impl ReturnedErrorStatus {
    /// The status for a returned error of the case named `case`, or for
    /// an error that is not a case of a sum type.
    pub fn for_case(&self, case: Option<&str>) -> u16 {
        case.and_then(|name| self.by_case.get(name)).copied().unwrap_or(self.status)
    }

    /// The status an answer is given, when it is a returned `Err`: its
    /// public JSON is `{"tag": "err", "err": E}`, and when `E` is a case of
    /// a sum type its JSON names the case (`"variant"`). Both servers write
    /// the answer with the same encoder and ask this, so they give the
    /// same status. `None` when the answer is not a returned `Err`.
    pub fn for_answer(&self, answer: &serde_json::Value) -> Option<u16> {
        if answer.get("tag").and_then(serde_json::Value::as_str) != Some("err") {
            return None;
        }
        let error = answer.get("err");
        let case = error
            .filter(|error| error.get("tag").and_then(serde_json::Value::as_str) == Some("variant"))
            .and_then(|error| error.get("variant"))
            .and_then(serde_json::Value::as_str);
        Some(self.for_case(case))
    }

    /// Every status a returned error of this type can be answered with.
    pub fn statuses(&self) -> BTreeSet<u16> {
        std::iter::once(self.status).chain(self.by_case.values().copied()).collect()
    }
}

/// The cases of a program's sum type, each with the status it names, if
/// it names one. A reader gives this from what it holds: the contract
/// from the declarations, native code from the lowered program.
pub type CasesOf<'a> = dyn Fn(DefId) -> Vec<(String, Option<u16>)> + 'a;

/// The cases of each sum type in a lowered program, with the status each
/// names: what a server that runs the lowered program reads.
pub fn cases_in(types: &[corvid_ir::IrType]) -> impl Fn(DefId) -> Vec<(String, Option<u16>)> + '_ {
    move |id| {
        types
            .iter()
            .find(|ty| ty.id == id)
            .map(|ty| ty.variants.iter().map(|case| (case.name.clone(), case.status)).collect())
            .unwrap_or_default()
    }
}

/// A reader that has no declarations to hand: every case answers the
/// default status.
pub fn no_cases(_: DefId) -> Vec<(String, Option<u16>)> {
    Vec::new()
}

/// What a returned `Err` is answered with, from the type the action
/// declares it returns. `None` when that type is not a `Result`, so no
/// `Err` can be returned and there is nothing to decide.
pub fn of_returned_error(declared_return: &Type, cases: &CasesOf<'_>) -> Option<ReturnedErrorStatus> {
    let Type::Result(_, error) = bare(declared_return) else { return None };
    let (status, by_case) = match bare(error) {
        Type::Conflict(..) => (CONFLICT, BTreeMap::new()),
        Type::Struct(id) => (
            REFUSED,
            cases(*id).into_iter().filter_map(|(name, status)| Some((name, status?))).collect(),
        ),
        _ => (REFUSED, BTreeMap::new()),
    };
    Some(ReturnedErrorStatus { status, by_case })
}

/// Every status the contract says a returned `Err` may be answered with,
/// lowest first: its `returned_error_status` and each case's own. Empty
/// when nothing can return an `Err`. The generated clients read a typed
/// `Err` from the body for exactly these.
pub fn listed_statuses(status: Option<u16>, by_case: Option<&BTreeMap<String, u16>>) -> Vec<u16> {
    let Some(status) = status else { return Vec::new() };
    let answered = ReturnedErrorStatus { status, by_case: by_case.cloned().unwrap_or_default() };
    answered.statuses().into_iter().collect()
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
    use super::{is_of_a_returned_error, no_cases, of_returned_error, ReturnedErrorStatus, CONFLICT, REFUSED};
    use corvid_resolve::DefId;
    use std::collections::BTreeMap;
    use corvid_types::Type;

    fn result(error: Type) -> Type {
        Type::Result(Box::new(Type::Int), Box::new(error))
    }

    #[test]
    fn an_error_of_the_actions_own_is_refused() {
        assert_eq!(of_returned_error(&result(Type::String), &no_cases).map(|s| s.status), Some(REFUSED));
        assert_eq!(REFUSED, 422);
    }

    #[test]
    fn a_conflict_is_a_conflict() {
        let conflict = Type::Conflict(Box::new(Type::Int), corvid_types::ConflictCases::ALL);
        assert_eq!(of_returned_error(&result(conflict), &no_cases).map(|s| s.status), Some(CONFLICT));
    }

    #[test]
    fn an_action_that_cannot_return_an_error_has_no_such_status() {
        assert_eq!(of_returned_error(&Type::String, &no_cases), None);
        assert_eq!(of_returned_error(&Type::Option(Box::new(Type::Int)), &no_cases), None);
    }

    #[test]
    fn the_marks_on_a_type_do_not_change_the_status() {
        assert_eq!(of_returned_error(&Type::Grounded(Box::new(result(Type::String))), &no_cases).map(|s| s.status), Some(REFUSED));
    }

    #[test]
    fn the_two_statuses_are_known_to_a_caller() {
        assert!(is_of_a_returned_error(REFUSED) && is_of_a_returned_error(CONFLICT));
        assert!(!is_of_a_returned_error(200) && !is_of_a_returned_error(400) && !is_of_a_returned_error(403));
        assert_eq!(CONFLICT, 409);
    }

    fn lend_error(_: DefId) -> Vec<(String, Option<u16>)> {
        vec![("NotFound".into(), Some(404)), ("OnLoan".into(), Some(409)), ("Banned".into(), None)]
    }

    #[test]
    fn a_case_that_names_its_status_is_answered_with_it() {
        let declared = result(Type::Struct(DefId(7)));
        let answered = of_returned_error(&declared, &lend_error).unwrap();
        assert_eq!(answered.for_case(Some("NotFound")), 404);
        assert_eq!(answered.for_case(Some("OnLoan")), 409);
        assert_eq!(answered.for_case(Some("Banned")), REFUSED);
        assert_eq!(answered.for_case(None), REFUSED);
        assert_eq!(answered.statuses().into_iter().collect::<Vec<_>>(), vec![404, 409, 422]);
    }

    #[test]
    fn an_error_type_with_no_marked_case_has_one_status() {
        let declared = result(Type::Struct(DefId(7)));
        let answered = of_returned_error(&declared, &|_| vec![("Banned".into(), None)]).unwrap();
        assert_eq!(answered, ReturnedErrorStatus { status: REFUSED, by_case: BTreeMap::new() });
    }

    #[test]
    fn the_contract_lists_each_status_once_lowest_first() {
        let by_case = BTreeMap::from([("NotFound".to_string(), 404), ("Down".to_string(), 503), ("Again".to_string(), 422)]);
        assert_eq!(super::listed_statuses(Some(422), Some(&by_case)), vec![404, 422, 503]);
        assert_eq!(super::listed_statuses(Some(409), None), vec![409]);
        assert!(super::listed_statuses(None, Some(&by_case)).is_empty());
    }

    #[test]
    fn the_status_is_read_from_the_answers_case() {
        let answered = of_returned_error(&result(Type::Struct(DefId(7))), &lend_error).unwrap();
        let case = |name: &str| serde_json::json!({"tag": "err", "err": {"tag": "variant", "type": "LendError", "variant": name, "fields": []}});
        assert_eq!(answered.for_answer(&case("NotFound")), Some(404));
        assert_eq!(answered.for_answer(&case("Banned")), Some(REFUSED));
        assert_eq!(answered.for_answer(&serde_json::json!({"tag": "err", "err": "too long"})), Some(REFUSED));
        assert_eq!(answered.for_answer(&serde_json::json!({"tag": "ok", "ok": 3})), None);
        assert_eq!(answered.for_answer(&serde_json::json!(3)), None);
        // An error that is a record holding a field named `variant` is not a case.
        assert_eq!(answered.for_answer(&serde_json::json!({"tag": "err", "err": {"variant": "NotFound"}})), Some(REFUSED));
    }

    #[test]
    fn it_is_written_for_a_built_server_and_read_back() {
        let answered = of_returned_error(&result(Type::Struct(DefId(7))), &lend_error).unwrap();
        let written = serde_json::to_string(&answered).unwrap();
        assert_eq!(serde_json::from_str::<ReturnedErrorStatus>(&written).unwrap(), answered);
        let plain = ReturnedErrorStatus { status: REFUSED, by_case: BTreeMap::new() };
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"status":422}"#);
    }

    #[test]
    fn a_conflict_has_no_cases_to_mark() {
        let conflict = Type::Conflict(Box::new(Type::Int), corvid_types::ConflictCases::ALL);
        assert!(of_returned_error(&result(conflict), &lend_error).unwrap().by_case.is_empty());
    }
}
