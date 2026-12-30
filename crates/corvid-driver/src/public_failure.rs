//! The public answer to a handler failure: what a browser, a partner or
//! an assistant may read when a route's handler stops with an error.
//!
//! An error's own text is written for the operator. It can hold a URL a
//! connector refused, a file path, a tool's message or a provider's
//! reply, none of which belongs in a browser. So the public answer is a
//! code naming the kind of stop and a fixed sentence written for that
//! code, holding only numbers the program declared. The full error goes
//! to the server's standard error, tagged with the route, so the operator
//! still sees it.
//!
//! One mapping serves every place a Corvid server answers a failure:
//! the `failed` event that ends a route stream and the `500`/`504` body
//! of an ordinary route in `corvid serve`, and the server
//! `corvid build --target server` generates.

use crate::{InterpErrorKind, RunError, RuntimeError};

/// The public form of a handler failure: `{"error": code, "detail": text}`
/// with the HTTP status an ordinary route answers it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicFailure {
    pub status: u16,
    pub error: &'static str,
    pub detail: String,
}

impl PublicFailure {
    fn new(status: u16, error: &'static str, detail: impl Into<String>) -> Self {
        Self { status, error, detail: detail.into() }
    }

    /// The `{error, detail}` JSON every failure answer carries.
    pub fn body(&self) -> serde_json::Value {
        serde_json::json!({ "error": self.error, "detail": self.detail })
    }
}

/// A stream item the server could not encode as the route's declared
/// item type. The reason names internal shapes, so it is logged, not sent.
pub fn unencodable_item() -> PublicFailure {
    let (error, detail) = corvid_runtime::public_failure_text::UNENCODABLE_ITEM;
    PublicFailure::new(500, error, detail)
}

/// Map a handler error to its public answer.
pub fn public_failure(error: &RunError) -> PublicFailure {
    match error {
        RunError::Interp(e) => interp_failure(&e.kind),
        _ => handler_failed(),
    }
}

fn interp_failure(kind: &InterpErrorKind) -> PublicFailure {
    use corvid_runtime::public_failure_text::TypedStop;
    let typed = |stop: TypedStop| PublicFailure::new(stop.status(), stop.code(), stop.detail());
    match kind {
        InterpErrorKind::Timeout { milliseconds } => typed(TypedStop::Timeout { milliseconds: *milliseconds }),
        InterpErrorKind::RequestTimeLimit { seconds } => {
            use corvid_runtime::request_limit::{late_sentence, LATE_CODE, LATE_STATUS};
            PublicFailure::new(LATE_STATUS, LATE_CODE, late_sentence(*seconds))
        }
        InterpErrorKind::BudgetExceeded { budget, .. } => typed(TypedStop::Budget { budget: *budget }),
        InterpErrorKind::TokenLimitExceeded { limit, .. } => typed(TypedStop::TokenLimit { limit: *limit }),
        InterpErrorKind::ConfidenceFloorBreached { floor, .. } => typed(TypedStop::ConfidenceFloor { floor: *floor }),
        InterpErrorKind::ApprovalDenied(_) | InterpErrorKind::Runtime(RuntimeError::ApprovalDenied { .. }) => {
            PublicFailure::new(403, "approval_denied", "an approval this request needed was denied")
        }
        InterpErrorKind::Runtime(RuntimeError::NoPersonToAsk { .. }) => {
            let (error, detail) = corvid_runtime::public_failure_text::NO_PERSON_TO_ASK;
            PublicFailure::new(500, error, detail)
        }
        InterpErrorKind::CallerLacksAuthority { .. } => typed(TypedStop::InsufficientAuthority),
        InterpErrorKind::Runtime(RuntimeError::ReplayDivergence(_)) => PublicFailure::new(
            500,
            "replay_divergence",
            "the replayed run asked for a step the recording does not hold",
        ),
        _ => handler_failed(),
    }
}

/// What the server's log adds to a handler's failure, when a value the
/// program built broke a field's rule: the line to write so the caller
/// is answered instead of the request stopping
/// (`docs/proposals/ask-a-rule-before-storing.md`). `types` are the
/// program's: the line is given only for a field of a record or a table,
/// which is what `check` asks. The caller's answer does not change: an
/// unchecked breach is the program's fault, and stays a `500`.
pub fn rule_to_ask_first(error: &RunError, types: &[corvid_ir::IrType]) -> Option<String> {
    let RunError::Interp(error) = error else { return None };
    let slot = match &error.kind {
        InterpErrorKind::RefinementViolated { type_name, field, .. } => format!("{type_name}.{field}"),
        InterpErrorKind::RuleRefused { slot, .. } => slot.clone(),
        _ => return None,
    };
    let (owner, field) = slot.split_once('.')?;
    corvid_ir::rule_can_be_asked(types, owner, field).then(|| corvid_ast::ask_the_rule_first(&slot))
}

/// The answer to any failure the mapping has no more specific code for.
pub fn handler_failed() -> PublicFailure {
    let (error, detail) = corvid_runtime::public_failure_text::HANDLER_FAILED;
    PublicFailure::new(500, error, detail)
}

/// The answer when the server could not start the handler at all. The
/// reason (a path, an OS error) is logged, not sent.
pub fn handler_not_started() -> PublicFailure {
    PublicFailure::new(
        500,
        "handler_spawn_failed",
        "the request handler could not be started; the server log has the details",
    )
}

/// The timeout sentence around its number, and its joining, shared with a
/// native route runner (`corvid_runtime::public_failure_text`).
pub use corvid_runtime::public_failure_text::{timeout_detail, TIMEOUT_DETAIL};

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::Span;
    use crate::InterpError;

    fn interp(kind: InterpErrorKind) -> RunError {
        RunError::Interp(InterpError::new(kind, Span::new(0, 0)))
    }

    /// The point of the mapping: an error whose own text holds a URL or a
    /// local path answers with a fixed sentence that holds neither.
    #[test]
    fn a_failure_never_carries_the_errors_own_text() {
        let leaky = [
            InterpErrorKind::Runtime(RuntimeError::ToolFailed {
                tool: "fetch".into(),
                message: "GET http://10.0.0.7:8080/admin refused; see /Users/ops/app/secrets.toml".into(),
            }),
            InterpErrorKind::DispatchFailed("connector call to https://vault.internal/v1 failed".into()),
            InterpErrorKind::Other("/var/lib/app/state.db is locked".into()),
            InterpErrorKind::Marshal("{\"debug\": \"C:\\\\app\\\\tools.dll\"}".into()),
        ];
        for kind in leaky {
            let failure = public_failure(&interp(kind));
            assert_eq!(failure.error, "handler_failed");
            assert_eq!(failure.status, 500);
            for leak in ["http", "/Users", "/var", "vault", "10.0.0.7", "dll", "\\"] {
                assert!(!failure.detail.contains(leak), "{leak} leaked: {}", failure.detail);
            }
        }
    }

    /// A value the program built that broke a field's rule stays the
    /// program's fault for the caller, and the log names the line to
    /// write. A stop that is no broken rule, or a rule of a variant's
    /// field, which `check` does not ask, gets no line.
    #[test]
    fn a_broken_rule_stays_a_500_and_the_log_names_the_check() {
        let span = Span::new(0, 0);
        let field = |name: &str, refinement| corvid_ir::IrField { name: name.into(), ty: corvid_types::Type::String, refinement, label: None, json_key: None, span };
        let rule = corvid_ast::Refinement::LenBetween { min: 2, max: 60, message: None };
        let person = corvid_ir::IrType {
            id: corvid_resolve::DefId(1),
            name: "Person".into(),
            fields: vec![field("name", Some(rule.clone())), field("note", None)],
            variants: Vec::new(),
            span,
        };
        let types = [person];
        let broken = |type_name: &str, field: &str| {
            interp(InterpErrorKind::RefinementViolated {
                type_name: type_name.into(),
                field: field.into(),
                rule: rule.clone(),
                measured: corvid_ast::Measured::Characters,
                value: "\"A\"".into(),
            })
        };
        let stop = broken("Person", "name");
        assert_eq!((public_failure(&stop).status, public_failure(&stop).error), (500, "handler_failed"));
        assert_eq!(
            rule_to_ask_first(&stop, &types).as_deref(),
            Some("to answer the caller instead, ask the rule first: `Person.name.check(...)`")
        );
        let by_calc = interp(InterpErrorKind::RuleRefused { slot: "Person.name".into(), rule: "tidy".into(), message: None, value: "\"A\"".into() });
        assert!(rule_to_ask_first(&by_calc, &types).is_some());
        assert_eq!(rule_to_ask_first(&broken("Circle", "radius"), &types), None);
        assert_eq!(rule_to_ask_first(&broken("Person", "note"), &types), None);
        assert_eq!(rule_to_ask_first(&interp(InterpErrorKind::Other("no".into())), &types), None);
        assert_eq!(rule_to_ask_first(&RunError::NoAgents, &types), None);
    }

    #[test]
    fn each_declared_stop_has_its_own_code() {
        let cases = [
            (InterpErrorKind::Timeout { milliseconds: 250 }, 504, "handler_timeout", "250 ms"),
            (InterpErrorKind::BudgetExceeded { budget: 0.5, used: 0.75 }, 500, "budget_exceeded", "$0.5000"),
            (InterpErrorKind::TokenLimitExceeded { limit: 100, used: 140 }, 500, "token_limit_exceeded", "100 tokens"),
            (InterpErrorKind::ConfidenceFloorBreached { floor: 0.8, actual: 0.2 }, 500, "confidence_below_floor", "0.800"),
            (InterpErrorKind::ApprovalDenied("refund".into()), 403, "approval_denied", "denied"),
            (
                InterpErrorKind::CallerLacksAuthority { action: "archive".into(), caller: "u1".into(), missing: "permission `board.edit`".into() },
                403,
                "insufficient_authority",
                "does not hold",
            ),
        ];
        for (kind, status, code, detail) in cases {
            let failure = public_failure(&interp(kind));
            assert_eq!((failure.status, failure.error), (status, code));
            assert!(failure.detail.contains(detail), "{}", failure.detail);
        }
        assert_eq!(public_failure(&RunError::NoAgents).error, "handler_failed");
        // A request past its limit is answered with the one body both
        // servers write.
        let late = public_failure(&interp(InterpErrorKind::RequestTimeLimit { seconds: 30 }));
        assert_eq!((late.status, late.body().to_string()), (corvid_runtime::request_limit::LATE_STATUS, corvid_runtime::request_limit::late_answer_body(30)));
    }
}
