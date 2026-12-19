//! The approver a held request re-runs under once a reviewer has approved
//! it: it answers yes to the one call the reviewer was shown, once, and
//! to nothing else.
//!
//! A reviewer approves what the queue showed them: `CloseAsRefunded(7,
//! "charged twice")`. The held request then runs again from its start,
//! and reaches its `approve` statements again. Data can have changed
//! since the request was held, so it can reach one with other arguments,
//! or reach another `approve` altogether. The re-run used to answer yes
//! to every one of them. Under this approver, anything but the approved
//! call is refused and remembered, and the server reports that the
//! request did not run as shown.
//!
//! Both servers re-run a held request under it: `corvid serve` through the
//! interpreter, and a built server's runner through the handler it was
//! compiled with.

use crate::approvals::{ApprovalDecision, ApprovalRequest, Approver};
use crate::RuntimeError;
use futures::future::BoxFuture;
use futures::FutureExt;
use std::sync::Mutex;

/// What the re-run asked for that the reviewer did not approve.
#[derive(Debug, Clone, PartialEq)]
pub enum NotGranted {
    /// An `approve` with another name or other arguments.
    Other { label: String, arguments: Vec<serde_json::Value> },
    /// The approved call again, after it was already answered once.
    Again,
}

pub struct GrantedApprover {
    label: String,
    arguments: Vec<serde_json::Value>,
    state: Mutex<Grant>,
}

#[derive(Default)]
struct Grant {
    used: bool,
    not_granted: Option<NotGranted>,
}

impl GrantedApprover {
    /// Grant the one call `label(arguments)`, as the queue stored it.
    pub fn new(label: String, arguments: Vec<serde_json::Value>) -> Self {
        Self { label, arguments, state: Mutex::new(Grant::default()) }
    }

    /// The first thing the re-run asked for that was not granted.
    pub fn not_granted(&self) -> Option<NotGranted> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).not_granted.clone()
    }

    /// Whether the approved call was reached and answered.
    pub fn used(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).used
    }

    /// The one call granted: its label and arguments.
    pub fn call(&self) -> (&str, &[serde_json::Value]) {
        (&self.label, &self.arguments)
    }

    /// Take what another process's copy of this approver saw: a built
    /// server's runner runs the held request in a run of its own, which
    /// says what its approver saw when it ends.
    pub fn settle(&self, used: bool, not_granted: Option<NotGranted>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.used = used;
        state.not_granted = not_granted;
    }
}

impl Approver for GrantedApprover {
    fn approve<'a>(&'a self, req: &'a ApprovalRequest) -> BoxFuture<'a, Result<ApprovalDecision, RuntimeError>> {
        async move {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let the_approved_call = req.label == self.label && req.args == self.arguments;
            let refused = match (the_approved_call, state.used) {
                (true, false) => {
                    state.used = true;
                    return Ok(ApprovalDecision::Approve);
                }
                (true, true) => NotGranted::Again,
                (false, _) => NotGranted::Other { label: req.label.clone(), arguments: req.args.clone() },
            };
            // Only the first is kept: it is what the reviewer must be told.
            state.not_granted.get_or_insert(refused);
            Ok(ApprovalDecision::Deny)
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(approver: &GrantedApprover, label: &str, arguments: Vec<serde_json::Value>) -> ApprovalDecision {
        let request = ApprovalRequest { label: label.to_string(), args: arguments };
        futures::executor::block_on(approver.approve(&request)).unwrap()
    }

    #[test]
    fn only_the_approved_call_is_answered_yes_and_only_once() {
        let granted = || GrantedApprover::new("CloseAsRefunded".into(), vec![json!(7), json!("charged twice")]);

        let approver = granted();
        assert!(!approver.used());
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]), ApprovalDecision::Approve);
        assert!(approver.used() && approver.not_granted().is_none());
        // The same call a second time was not approved twice.
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]), ApprovalDecision::Deny);
        assert_eq!(approver.not_granted(), Some(NotGranted::Again));

        // Other arguments.
        let approver = granted();
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(8), json!("charged twice")]), ApprovalDecision::Deny);
        assert_eq!(approver.not_granted(), Some(NotGranted::Other { label: "CloseAsRefunded".into(), arguments: vec![json!(8), json!("charged twice")] }));
        assert!(!approver.used());

        // Another `approve`, after the approved one: the first refusal is kept.
        let approver = granted();
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]), ApprovalDecision::Approve);
        assert_eq!(ask(&approver, "NotifyCustomer", vec![json!(7)]), ApprovalDecision::Deny);
        assert_eq!(ask(&approver, "Escalate", vec![]), ApprovalDecision::Deny);
        assert_eq!(approver.not_granted(), Some(NotGranted::Other { label: "NotifyCustomer".into(), arguments: vec![json!(7)] }));
    }
}
