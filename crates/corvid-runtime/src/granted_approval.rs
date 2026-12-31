//! The approver a held request re-runs under once a reviewer has approved
//! it: it answers yes to the calls reviewers were shown, each once, in the
//! order they were approved, and to nothing else.
//!
//! A reviewer approves what the queue showed them: `CloseAsRefunded(7,
//! "charged twice")`. The held request then runs again from its start,
//! and reaches its `approve` statements again. Data can have changed
//! since the request was held, so it can reach one with other arguments.
//! Under this approver, anything but the next approved call is refused and
//! remembered, and the server reports that the request did not run as
//! shown. The same call asked of another role is one of those: what a
//! manager approved is not what `approve ... by "finance"` asks for.
//!
//! A request can reach more than one `approve`
//! (`docs/proposals/several-approvals-in-one-request.md`). Each is a step,
//! shown to a reviewer in turn. The approver is given every step approved
//! so far, the earlier ones read from the approval queue and the last the
//! one this reviewer approved. When the run has been answered yes to all
//! of them and reaches another `approve`, that is the next step: the
//! approver keeps it and stops the run there, as a request that reaches
//! its first `approve` is stopped, so nothing after it runs. The server
//! then queues it for a reviewer.
//!
//! Both servers re-run a held request under it: `corvid serve` through the
//! interpreter, and a built server's runner through the handler it was
//! compiled with.

use crate::approvals::{ApprovalDecision, ApprovalRequest, Approver};
use crate::RuntimeError;
use futures::future::BoxFuture;
use futures::FutureExt;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// One approved call: the `approve` label and its arguments.
pub type Call = (String, Vec<serde_json::Value>);

/// What the re-run asked for that no reviewer approved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NotGranted {
    /// An `approve` with another name or other arguments than the step it
    /// had reached, which was `expected`.
    Other { label: String, arguments: Vec<serde_json::Value>, expected: Call },
    /// The step it had reached, asked of the role `asks`, where a reviewer
    /// of the role `decided` had approved it.
    OtherRole { step: Call, asks: String, decided: String },
}

/// Whose decision each granted step was, so a step is answered yes only
/// where its `approve` asks for that role.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DecidedBy {
    /// The role that decided each granted step, in the steps' order.
    pub steps: Vec<String>,
    /// The role an `approve` that names none with `by` is for: its entry
    /// point's.
    pub entry_point: Option<String>,
}

impl DecidedBy {
    /// The role that decided step `index` and the one its `approve`, which
    /// names `role`, asks for, when the two differ.
    fn other_than_asked(&self, index: usize, role: Option<&str>) -> Option<(String, String)> {
        let decided = self.steps.get(index)?;
        let asks = role.or(self.entry_point.as_deref())?;
        (decided != asks).then(|| (decided.clone(), asks.to_string()))
    }
}

pub struct GrantedApprover {
    calls: Vec<Call>,
    decided_by: DecidedBy,
    /// The id the next step will be queued under, which the run's stop
    /// names.
    next_id: String,
    state: Mutex<Grant>,
}

#[derive(Default)]
struct Grant {
    answered: usize,
    not_granted: Option<NotGranted>,
    next: Option<Call>,
    /// A call made before the last granted step that the request's record
    /// does not hold (`crate::held_record`): it was not made.
    work_changed: Option<String>,
    /// The role the next step's `approve` names with `by`, if any.
    next_role: Option<String>,
}

impl GrantedApprover {
    /// The role the next step's `approve` names with `by`: its reviewers
    /// are that role's. `None` when it names none, and the step takes its
    /// entry point's role.
    pub fn next_step_role(&self) -> Option<String> {
        self.lock().next_role.clone()
    }

    /// Grant the one call `label(arguments)`, as the queue stored it.
    pub fn new(label: String, arguments: Vec<serde_json::Value>) -> Self {
        Self::steps(vec![(label, arguments)], String::new())
    }

    /// Grant `calls`, each once and in this order: the steps of one
    /// request approved so far, the last the one just approved. Another
    /// `approve` reached after them all is the next step, to be queued as
    /// `next_id`.
    pub fn steps(calls: Vec<Call>, next_id: String) -> Self {
        Self { calls, decided_by: DecidedBy::default(), next_id, state: Mutex::new(Grant::default()) }
    }

    /// The same, each step held to the role that decided it.
    pub fn decided_by(mut self, decided_by: DecidedBy) -> Self {
        self.decided_by = decided_by;
        self
    }

    /// Whose decision each granted step was.
    pub fn roles(&self) -> &DecidedBy {
        &self.decided_by
    }

    /// The first thing the re-run asked for that was not granted.
    pub fn not_granted(&self) -> Option<NotGranted> {
        self.lock().not_granted.clone()
    }

    /// Whether every granted call was reached and answered.
    pub fn used(&self) -> bool {
        self.lock().answered == self.calls.len()
    }

    /// How many of the granted calls were reached and answered.
    pub fn answered(&self) -> usize {
        self.lock().answered
    }

    /// The `approve` the run reached after every granted call: the next
    /// step, which no reviewer has been shown yet.
    pub fn next_step(&self) -> Option<Call> {
        self.lock().next.clone()
    }

    /// The call just approved: the last granted, as `(label, arguments)`.
    pub fn call(&self) -> (&str, &[serde_json::Value]) {
        self.calls.last().map(|(label, arguments)| (label.as_str(), arguments.as_slice())).unwrap_or(("", &[]))
    }

    /// Every granted call, in order.
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }

    /// The id the next step will be queued under.
    pub fn next_id(&self) -> &str {
        &self.next_id
    }

    /// Whether the run is still before its last granted step: every call
    /// it makes there was made when the request was asked, or on an
    /// earlier step's run, and is served from the request's record.
    pub fn before_last_step(&self) -> bool {
        self.lock().answered < self.calls.len()
    }

    /// Note that the run reached `call` before its last granted step, and
    /// the request's record does not hold it, so it was not made.
    pub fn refuse_changed_work(&self, call: String) {
        let mut state = self.lock();
        if state.work_changed.is_none() {
            state.work_changed = Some(call);
        }
    }

    /// The call the run reached before its last granted step that its
    /// record did not hold, if it reached one.
    pub fn work_changed(&self) -> Option<String> {
        self.lock().work_changed.clone()
    }

    /// Take what another process's copy of this approver saw: a built
    /// server's runner runs the held request in a run of its own, which
    /// says what its approver saw when it ends.
    pub fn settle(&self, answered: usize, not_granted: Option<NotGranted>, next: Option<Call>) {
        let mut state = self.lock();
        state.answered = answered.min(self.calls.len());
        state.not_granted = not_granted;
        state.next = next;
    }

    /// The role the next step's `approve` named, as a run in another
    /// process saw it (a built server's held run), so the decision queues
    /// the next step for that role's reviewers.
    pub fn settle_next_role(&self, role: Option<String>) {
        self.lock().next_role = role;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Grant> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Approver for GrantedApprover {
    fn approve<'a>(&'a self, req: &'a ApprovalRequest) -> BoxFuture<'a, Result<ApprovalDecision, RuntimeError>> {
        self.approve_by(req, None)
    }

    /// As [`Self::approve`]; a next step keeps the role its `approve`
    /// names, so it is queued for that role's reviewers.
    fn approve_by<'a>(&'a self, req: &'a ApprovalRequest, role: Option<&'a str>) -> BoxFuture<'a, Result<ApprovalDecision, RuntimeError>> {
        async move {
            let mut state = self.lock();
            // The run was stopped already; nothing further is approved.
            if state.not_granted.is_some() || state.next.is_some() || state.work_changed.is_some() {
                return Ok(ApprovalDecision::Deny);
            }
            let Some(expected) = self.calls.get(state.answered) else {
                // Every granted step was answered: this `approve` is the
                // next step. The run stops here, as at a first `approve`.
                state.next = Some((req.label.clone(), req.args.clone()));
                state.next_role = role.map(str::to_string);
                return Err(RuntimeError::ApprovalQueued { approval_id: self.next_id.clone() });
            };
            if req.label == expected.0 && req.args == expected.1 {
                if let Some((decided, asks)) = self.decided_by.other_than_asked(state.answered, role) {
                    state.not_granted = Some(NotGranted::OtherRole { step: expected.clone(), asks, decided });
                    return Ok(ApprovalDecision::Deny);
                }
                state.answered += 1;
                return Ok(ApprovalDecision::Approve);
            }
            state.not_granted = Some(NotGranted::Other { label: req.label.clone(), arguments: req.args.clone(), expected: expected.clone() });
            Ok(ApprovalDecision::Deny)
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(approver: &GrantedApprover, label: &str, arguments: Vec<serde_json::Value>) -> Result<ApprovalDecision, RuntimeError> {
        let request = ApprovalRequest { label: label.to_string(), args: arguments };
        futures::executor::block_on(approver.approve(&request))
    }

    fn refund() -> Call {
        ("CloseAsRefunded".into(), vec![json!(7), json!("charged twice")])
    }

    /// What a manager approved is not granted where the run now asks
    /// finance for it, by name or as its entry point's role.
    #[test]
    fn a_step_is_answered_only_for_the_role_that_decided_it() {
        let ask_by = |approver: &GrantedApprover, role: Option<&str>| {
            let request = ApprovalRequest { label: refund().0, args: refund().1 };
            futures::executor::block_on(approver.approve_by(&request, role)).unwrap()
        };
        let decided = |entry_point: &str| {
            GrantedApprover::new(refund().0, refund().1).decided_by(DecidedBy { steps: vec!["manager".into()], entry_point: Some(entry_point.into()) })
        };
        assert_eq!(ask_by(&decided("manager"), None), ApprovalDecision::Approve);
        assert_eq!(ask_by(&decided("clerk"), Some("manager")), ApprovalDecision::Approve);
        for (approver, role) in [(decided("manager"), Some("finance")), (decided("finance"), None)] {
            assert_eq!(ask_by(&approver, role), ApprovalDecision::Deny);
            assert_eq!(approver.not_granted(), Some(NotGranted::OtherRole { step: refund(), asks: "finance".into(), decided: "manager".into() }));
            assert!(!approver.used(), "nothing was granted");
        }
    }

    #[test]
    fn only_the_approved_call_is_answered_yes() {
        let granted = || GrantedApprover::new(refund().0, refund().1);

        let approver = granted();
        assert!(!approver.used());
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]).unwrap(), ApprovalDecision::Approve);
        assert!(approver.used() && approver.not_granted().is_none() && approver.next_step().is_none());

        // Other arguments.
        let approver = granted();
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(8), json!("charged twice")]).unwrap(), ApprovalDecision::Deny);
        assert_eq!(
            approver.not_granted(),
            Some(NotGranted::Other { label: "CloseAsRefunded".into(), arguments: vec![json!(8), json!("charged twice")], expected: refund() })
        );
        assert!(!approver.used());
    }

    #[test]
    fn an_approve_after_every_granted_step_is_the_next_step_and_stops_the_run() {
        let approver = GrantedApprover::steps(vec![refund()], "apr-1-step-2".into());
        assert_eq!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]).unwrap(), ApprovalDecision::Approve);
        match ask(&approver, "NotifyCustomer", vec![json!(7)]) {
            Err(RuntimeError::ApprovalQueued { approval_id }) => assert_eq!(approval_id, "apr-1-step-2"),
            other => panic!("the run stops for the next step, not {other:?}"),
        }
        assert_eq!(approver.next_step(), Some(("NotifyCustomer".into(), vec![json!(7)])));
        assert!(approver.used() && approver.not_granted().is_none());
        // The same call again is a step of its own: it was approved once.
        let approver = GrantedApprover::steps(vec![refund()], "next".into());
        assert!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]).is_ok());
        assert!(ask(&approver, "CloseAsRefunded", vec![json!(7), json!("charged twice")]).is_err());
        assert_eq!(approver.next_step(), Some(refund()));
    }

    #[test]
    fn steps_are_answered_in_order_and_each_once() {
        let steps = vec![("First".to_string(), vec![json!(4)]), ("Second".to_string(), vec![json!(4)])];
        let approver = GrantedApprover::steps(steps.clone(), "next".into());
        assert_eq!(ask(&approver, "First", vec![json!(4)]).unwrap(), ApprovalDecision::Approve);
        assert_eq!(ask(&approver, "Second", vec![json!(4)]).unwrap(), ApprovalDecision::Approve);
        assert!(approver.used() && approver.next_step().is_none());

        // Out of order: the second asked where the first was expected.
        let approver = GrantedApprover::steps(steps.clone(), "next".into());
        assert_eq!(ask(&approver, "Second", vec![json!(4)]).unwrap(), ApprovalDecision::Deny);
        assert_eq!(approver.not_granted(), Some(NotGranted::Other { label: "Second".into(), arguments: vec![json!(4)], expected: steps[0].clone() }));
        assert_eq!(approver.answered(), 0);

        // An earlier step whose data changed is refused, naming that step.
        let approver = GrantedApprover::steps(steps.clone(), "next".into());
        assert_eq!(ask(&approver, "First", vec![json!(5)]).unwrap(), ApprovalDecision::Deny);
        assert_eq!(approver.not_granted(), Some(NotGranted::Other { label: "First".into(), arguments: vec![json!(5)], expected: steps[0].clone() }));
    }
}
