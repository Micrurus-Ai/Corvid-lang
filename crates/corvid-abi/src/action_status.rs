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

use corvid_public_json::returned_refusal::InputField;
use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::{BTreeMap, BTreeSet};

/// The action's own rule refused a request that was well formed.
pub const REFUSED: u16 = 422;

/// The stored row had moved on: `Changed`, `Deleted` or `Taken`.
pub const CONFLICT: u16 = 409;

/// A value the program asked a field's rule about, and returned refused
/// (`Type.field.check(value)`, `docs/proposals/ask-a-rule-before-storing.md`):
/// the status a refused input has.
pub const REFUSED_VALUE: u16 = 400;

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
    /// Whether the declared error is a `Refused`, or a list of them: a
    /// value the program asked a field's rule about. Its answer is the one
    /// a refused input gets, [`REFUSED_VALUE`] with the body the one
    /// writer of refusals writes ([`ReturnedErrorStatus::refused_input`]),
    /// and never the returned value as a typed `Err`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refusal: bool,
    /// For a refusal, the fields of the request's input ([`input_of`]):
    /// the answer names a refused field as its form does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input: Vec<InputField>,
}

impl ReturnedErrorStatus {
    /// This status, answering a request to `handler` of `ir`: a returned
    /// refusal then names its field as that request's input does.
    pub fn of_request_to(mut self, ir: &corvid_ir::IrFile, handler: &str) -> Self {
        if self.refusal {
            self.input = input_of(ir, handler);
        }
        self
    }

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

    /// The refusal that answers `answer`, the returned value's public
    /// JSON, when the declared error is a `Refused` and `answer` is a
    /// returned `Err`: each refused field as an entry of a refused input,
    /// for a request whose input was `sent` so
    /// ([`corvid_public_json::returned_refusal`]). Both servers answer a
    /// returned refusal with this, at the status [`Self::for_answer`]
    /// gives. `None` for any other declared error or answer, whose body is
    /// the value that was returned.
    pub fn refused_input(&self, answer: &serde_json::Value, sent: corvid_public_json::refused_input::Sent) -> Option<corvid_public_json::refused_input::RefusedInput> {
        self.refusal.then(|| corvid_public_json::returned_refusal::of_answer(answer, sent, &self.input)).flatten()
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
        error if is_a_refusal(error) => return Some(ReturnedErrorStatus { status: REFUSED_VALUE, by_case: BTreeMap::new(), refusal: true, input: Vec::new() }),
        _ => (REFUSED, BTreeMap::new()),
    };
    Some(ReturnedErrorStatus { status, by_case, refusal: false, input: Vec::new() })
}

/// The fields of the input a request to `handler` sends, the agent of a
/// route or an action: a route's body, then its query, or the record an
/// action takes as its whole input. An action that takes separate values
/// has no record, and a refusal names each by its parameter.
pub fn input_of(ir: &corvid_ir::IrFile, handler: &str) -> Vec<InputField> {
    let fields = |ty: &Type| {
        let id = match bare(ty) {
            Type::Struct(id) => *id,
            Type::ImportedStruct(imported) => imported.def_id,
            _ => return Vec::new(),
        };
        ir.types.iter().find(|declared| declared.id == id).map(|record| record.fields.iter().map(InputField::of).collect()).unwrap_or_default()
    };
    let route = ir.servers.iter().flat_map(|server| &server.routes).find(|route| route.handler_agent == handler);
    if let Some(route) = route {
        return route.body_ty.iter().chain(&route.query_ty).flat_map(fields).collect();
    }
    let action = ir.agents.iter().find(|agent| agent.name == handler);
    action.and_then(|agent| corvid_types::action_input::whole_input_type(agent.params.iter().map(|param| &param.ty))).map(fields).unwrap_or_default()
}

/// Whether a declared error type is a refusal the program returns: the
/// built-in `Refused`, or a list of them, to refuse several fields at
/// once. A program's own type named `Refused` is a record of its own, and
/// is not one.
fn is_a_refusal(error: &Type) -> bool {
    match error {
        Type::Refused => true,
        Type::List(item) => matches!(bare(item), Type::Refused),
        _ => false,
    }
}

/// Every status the contract says a returned `Err` may be answered with,
/// lowest first: its `returned_error_status` and each case's own. Empty
/// when nothing can return an `Err`. The generated clients read a typed
/// `Err` from the body for exactly these.
pub fn listed_statuses(status: Option<u16>, by_case: Option<&BTreeMap<String, u16>>) -> Vec<u16> {
    let Some(status) = status else { return Vec::new() };
    let answered = ReturnedErrorStatus { status, by_case: by_case.cloned().unwrap_or_default(), refusal: false, input: Vec::new() };
    answered.statuses().into_iter().collect()
}

/// Whether a callable that returns `response_type` answers a returned
/// `Err` as a refused input: its error is the built-in `Refused`, or a
/// list of them (`Type.field.check(value)`). The contract lists no
/// status of a returned error for it, which is what tells it from a
/// program's own type named `Refused`, whose `Err` is answered `422` with
/// the value. OpenAPI and every generated client ask this, so none of
/// them describes an `Err` that never arrives.
pub(crate) fn returns_a_refusal(response_type: &str, returned_error_status: Option<u16>) -> bool {
    use crate::sdk_gen::TypeName;
    let declared = TypeName::parse(response_type);
    let refused = |error: &TypeName| error.head == "Refused" || (error.head == "List" && error.args.first().is_some_and(|item| item.head == "Refused"));
    returned_error_status.is_none() && declared.head == "Result" && declared.args.len() == 2 && refused(declared.arg(1))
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
        assert_eq!(answered, ReturnedErrorStatus { status: REFUSED, by_case: BTreeMap::new(), refusal: false, input: Vec::new() });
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
        let plain = ReturnedErrorStatus { status: REFUSED, by_case: BTreeMap::new(), refusal: false, input: Vec::new() };
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"status":422}"#);
    }

    /// A returned `Refused`, or a list of them, is answered as a refused
    /// input is: `400`, with the refusal writer's body and not the value.
    #[test]
    fn a_returned_refusal_is_answered_as_a_refused_input() {
        use corvid_public_json::refused_input::Sent;
        let one = of_returned_error(&result(Type::Refused), &no_cases).unwrap();
        assert_eq!((one.status, one.refusal), (super::REFUSED_VALUE, true));
        assert_eq!(super::REFUSED_VALUE, 400);
        let several = of_returned_error(&result(Type::List(Box::new(Type::Refused))), &no_cases).unwrap();
        assert_eq!((several.status, several.refusal), (400, true));

        let answer = serde_json::json!({"tag": "err", "err": {"field": "name", "rule": "len_between(2, 60)", "message": "Write text of 2 to 60 characters.", "found": "\"A\""}});
        assert_eq!(one.for_answer(&answer), Some(400));
        let body = one.refused_input(&answer, Sent::ActionParameter).unwrap().to_json();
        assert_eq!(body["refused"][0]["path"], "name");
        assert_eq!(body["refused"][0]["message"], "Write text of 2 to 60 characters.");
        // What it returned when it did not refuse is the value, as ever.
        assert!(one.refused_input(&serde_json::json!({"tag": "ok", "ok": 3}), Sent::ActionParameter).is_none());
        // Any other declared error is answered with the value it returned.
        let plain = of_returned_error(&result(Type::String), &no_cases).unwrap();
        assert!(!plain.refusal && plain.refused_input(&answer, Sent::ActionParameter).is_none());
        // The flag is carried to a built server, and left out when unset.
        let written = serde_json::to_string(&one).unwrap();
        assert_eq!(written, r#"{"status":400,"refusal":true}"#);
        assert_eq!(serde_json::from_str::<ReturnedErrorStatus>(&written).unwrap(), one);
        // A status of a returned error stays one a client reads a typed
        // `Err` for; a refusal's is not one.
        assert!(!is_of_a_returned_error(super::REFUSED_VALUE));
    }

    #[test]
    fn a_conflict_has_no_cases_to_mark() {
        let conflict = Type::Conflict(Box::new(Type::Int), corvid_types::ConflictCases::ALL);
        assert!(of_returned_error(&result(conflict), &lend_error).unwrap().by_case.is_empty());
    }
}
