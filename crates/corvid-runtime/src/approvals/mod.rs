//! Approval flow.
//!
//! When the interpreter encounters a dangerous tool call after an `approve`
//! statement, it asks the runtime's `Approver` whether the action is
//! permitted. Two built-in approvers ship:
//!
//! * `StdinApprover` — interactive, the default for `corvid run`.
//! * `ProgrammaticApprover` — wraps a closure, used by tests, CI, and
//!   embedding hosts that want to plug their own auth system in.
//!
//! Programs select an approver via `Runtime::set_approver`. There is no
//! "default approve all" here — that would weaken the safety
//! story. Tests that need it construct `ProgrammaticApprover::always_yes`
//! explicitly so the intent is on the page.

use std::sync::atomic::{AtomicU64, Ordering};

mod approver_impls;
pub use approver_impls::{declared_risk, with_declared_risk, ProgrammaticApprover, StdinApprover, UndeclaredCheckApprover};
// Approval data types and the `Approver` trait moved to
// `corvid-runtime-core` across slices 33J7b-3b (token), 33J7b-3c
// (card + request + decision), and 33J7b-3e (trait). Re-exported
// here so existing `corvid_runtime::approvals::Foo` paths keep
// resolving for native consumers (D6 in
// docs/meta/runtime-split-design.md). The `ProgrammaticApprover` /
// `StdinApprover` impls stay in this crate because they pull
// host-only deps (tokio for stdin async, `std::thread::sleep` for
// bench-latency injection); the trait being core-resident is what
// lets future browser-native approver impls satisfy the same
// contract.
pub use corvid_runtime_core::approval_card::{
    ApprovalCard, ApprovalCardArgument, ApprovalRisk,
};
pub use corvid_runtime_core::approval_request::{ApprovalDecision, ApprovalRequest};
pub use corvid_runtime_core::approval_token::{ApprovalToken, ApprovalTokenScope};
pub use corvid_runtime_core::approver::Approver;

pub(super) static BENCH_APPROVAL_WAIT_NS: AtomicU64 = AtomicU64::new(0);

pub fn bench_approval_wait_ns() -> u64 {
    BENCH_APPROVAL_WAIT_NS.load(Ordering::Relaxed)
}

fn profile_enabled() -> bool {
    std::env::var("CORVID_PROFILE_EVENTS").ok().as_deref() == Some("1")
}

pub(super) fn emit_wait_profile(kind: &str, name: &str, nominal_ms: u64, actual_ms: f64) {
    if !profile_enabled() {
        return;
    }
    let event = serde_json::json!({
        "kind": "wait",
        "source_kind": kind,
        "name": name,
        "nominal_ms": nominal_ms,
        "actual_ms": actual_ms,
    });
    eprintln!("CORVID_PROFILE_JSON={event}");
}



#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn req() -> ApprovalRequest {
        ApprovalRequest {
            label: "IssueRefund".into(),
            args: vec![json!("ord_1"), json!(99.99)],
        }
    }

    #[tokio::test]
    async fn always_yes_approves() {
        let a = ProgrammaticApprover::always_yes();
        let r = req();
        assert_eq!(a.approve(&r).await.unwrap(), ApprovalDecision::Approve);
    }

    #[tokio::test]
    async fn always_no_denies() {
        let a = ProgrammaticApprover::always_no();
        let r = req();
        assert_eq!(a.approve(&r).await.unwrap(), ApprovalDecision::Deny);
    }

    #[tokio::test]
    async fn predicate_can_inspect_request() {
        let a = ProgrammaticApprover::new(|r| {
            if r.label == "IssueRefund" {
                ApprovalDecision::Approve
            } else {
                ApprovalDecision::Deny
            }
        });
        assert_eq!(a.approve(&req()).await.unwrap(), ApprovalDecision::Approve);
    }

    #[test]
    fn approval_card_does_not_guess_risk_and_redacts_sensitive_values() {
        let req = ApprovalRequest {
            label: "ChargeCard".into(),
            args: vec![json!("4242424242424242"), json!(125.00)],
        };

        let card = req.card();

        assert_eq!(card.title, "Charge Card");
        assert_eq!(card.risk, ApprovalRisk::NotDeclared);
        assert_eq!(card.arguments[0].value, json!("<redacted>"));
        assert!(card.arguments[0].redacted);
        let rendered = card.render_text();
        assert!(rendered.contains("corvid approval card"));
        assert!(rendered.contains("why: program requested approval"));
        assert!(rendered.contains("preview:"));
        assert!(rendered.contains("risk: not declared"));
        assert!(!rendered.contains("money-moving operation"));
        assert!(rendered.contains("arg 0 [string] (redacted) = \"<redacted>\""));
        let html = card.render_html();
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("Charge Card"));
        assert!(html.contains("&lt;redacted&gt;"));
    }

    // The two `approval_token_*` tests that previously lived here
    // moved with the type to `corvid-runtime-core::approval_token`'s
    // own `#[cfg(test)] mod tests` in slice 33J7b-3b. Co-located unit
    // tests follow their type per CLAUDE.md's file-responsibility
    // carve-out 1.
}
