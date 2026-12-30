//! This server, as the runtime's approval answers need it
//! (`corvid_runtime::approval_decisions`): a held request runs in the
//! interpreter, under the served runtime with only its approver swapped.

use std::sync::Arc;

use corvid_driver::run_ir_answering_page;

use super::approval_endpoints::held_entry_point;
use super::caller::authorize_stored_actor;
use super::public_failure::{log_failure, public_failure};
use super::reply::{approved_answer, reply_encoding};
use super::{activity_log, begun_decision, granted_approval, held_requests, time_limit, ServeState};

/// This server, as the runtime's decisions need it: the held request runs
/// in the interpreter, under the served runtime with only its approver
/// swapped. Each decision gets its own, whose ledger holds the model calls
/// of the one run it releases, so that run is charged to its call
/// ([`corvid_runtime::approval_decisions::DecisionServer::charge_run`]).
pub(super) struct Serving<'a>(pub(super) &'a ServeState, corvid_runtime::LlmUsageLedger);

impl<'a> Serving<'a> {
    pub(super) fn new(state: &'a ServeState) -> Self {
        Self(state, corvid_runtime::LlmUsageLedger::new())
    }
}

impl corvid_runtime::approval_decisions::DecisionServer for Serving<'_> {
    type Held = held_requests::HeldRequest;
    type Decision = begun_decision::BegunDecision;

    fn queue(&self) -> &corvid_runtime::approval_queue::ApprovalQueueRuntime {
        &self.0.approval_queue
    }

    fn results(&self) -> &corvid_runtime::approved_results::ApprovedResults {
        &self.0.approved_results
    }

    fn begin(&self, id: &str, tenant_id: &str) -> Result<Self::Decision, corvid_runtime::approval_decision::CannotBegin> {
        begun_decision::begin(self.0, id, tenant_id)
    }

    fn held(&self, id: &str) -> Option<Result<Self::Held, held_requests::CannotRestore>> {
        self.0.held_requests.get(id, &self.0.ir.agents, &self.0.ir.types)
    }

    fn handler_of<'h>(&self, held: &'h Self::Held) -> &'h str {
        &held.agent
    }

    fn drop_held(&self, id: &str) {
        self.0.held_requests.remove(id);
    }

    fn held_failed(&self, id: &str, detail: &str) {
        self.0.held_requests.set_error(id, detail);
    }

    fn hold_for_next(&self, id: &str, next_id: &str) -> Result<(), String> {
        self.0.held_requests.carry(id, next_id)
    }

    fn last_held_error(&self, id: &str) -> Option<String> {
        self.0.held_requests.last_error(id)
    }

    fn may_still_ask(&self, handler: &str, record: &corvid_runtime::approval_queue::ApprovalQueueRecord) -> bool {
        // Their roles are read fresh and the decision audited, as a durable
        // run checks its person before every run.
        match held_entry_point(self.0, handler) {
            Some((policy, path)) if policy.requires_auth() => {
                authorize_stored_actor(self.0, &record.requester_actor_id, &record.tenant_id, &policy, &path).is_ok()
            }
            _ => true,
        }
    }

    async fn run(&self, held: Self::Held, approver: Arc<granted_approval::GrantedApprover>) -> corvid_runtime::approval_decisions::Ran {
        use corvid_runtime::approval_decisions::Ran;
        // A held upload is read back from its kept file, checked against its
        // SHA-256 first: the run never goes ahead on other bytes.
        let args = match self.0.held_requests.with_kept_files(held.args, &held.kept) {
            Ok(args) => args,
            Err(detail) => return Ran::Failed { detail },
        };
        // The served runtime with only its approver swapped, as each request
        // gets one: the connector mode, connector calls, model wiring, caller
        // tokens, tools and policies are all the ones serve started with. A
        // fresh runtime here dropped the connector mode and the model wiring,
        // so an approved request that reached a connector or a model failed.
        // Its own model calls go to this decision's ledger too, so what
        // the run spent is charged to its call; a call served from the
        // request's record is not, since the run that made it paid.
        let bypass_runtime = self.0.runtime.with_approver(approver.clone()).with_run_usage(self.1.clone());
        // Bound to what the request did, so nothing before its last
        // approved step is done again (`corvid_runtime::held_record`). A
        // request held by a release that kept no record runs from its
        // start, as it did then.
        let bypass_runtime = match &held.record_key {
            Some(key) => bypass_runtime.with_held_record(Arc::new(corvid_runtime::held_record::HeldRecord::approved_run(
                self.0.held_requests.call_records(),
                key.clone(),
                approver.clone(),
            ))),
            None => bypass_runtime,
        };
        // The time it waited for the reviewer does not count: its limit
        // starts again from zero (`super::time_limit`).
        let bypass_runtime = time_limit::limited(&bypass_runtime, time_limit::of_handler(&self.0.ir, &held.agent));
        let (ir, agent, runtime) = (self.0.ir.clone(), held.agent.clone(), bypass_runtime.clone());
        let run = async move { run_ir_answering_page(&ir, Some(&agent), args, &runtime).await };
        let ended = time_limit::in_time("approved execution", &bypass_runtime, run).await.unwrap_or_else(|| Err(time_limit::late(&bypass_runtime)));
        let reply = reply_encoding(self.0, &held.agent);
        match ended {
            Ok((value, page_status)) => Ran::Answered {
                returned_error: super::reply::returned_an_error(&value),
                encoded: reply.encode(&value, &reply.ty),
                page_status,
            },
            // The run stopped at the request's next `approve`, which waits
            // for a reviewer: not a failure, and the decision says so.
            Err(_) if approver.next_step().is_some() => Ran::Failed { detail: String::new() },
            // The run reached a call its record does not hold, before its
            // last approved step, and was stopped there; the decision says
            // so, and nothing is logged as a failure.
            Err(_) if approver.work_changed().is_some() => Ran::Failed { detail: String::new() },
            // The answer and the `last_handler_error` a reviewer reads carry
            // the public sentence, never the error's own text, which may
            // hold a URL or a path; the log has it all.
            Err(err) => {
                let failure = public_failure(&err);
                log_failure("approved execution", &failure, &err.user_facing_detail());
                Ran::Failed { detail: failure.detail }
            }
        }
    }

    fn decided_answer(&self, handler: &str, status: &str, detail: Option<String>, result: serde_json::Value) -> serde_json::Value {
        approved_answer(self.0, handler, status, detail, result)
    }

    fn reviewed(&self, id: &str, reviewer: &str, decision: corvid_runtime::approval_activity::Reviewed) {
        activity_log::reviewed(self.0, id, reviewer, decision);
    }

    fn waits_for_next_step(&self, id: &str, next_id: &str) {
        activity_log::waits_for_next_step(self.0, id, next_id);
    }

    fn ran_after_approval(&self, id: &str, handler: &str, ran: &corvid_runtime::approval_decisions::Ran) {
        let _ = handler;
        activity_log::ran_after_approval(self.0, id, ran);
    }

    fn charge_run(&self, id: &str) {
        activity_log::charge_after_approval(self.0, id, &self.1);
    }

    fn log_internal(&self, route: &str, code: &str, cause: &str) {
        super::public_failure::log_internal_failure(route, code, cause);
    }

    fn step_policy(&self, handler: &str) -> corvid_runtime::approval_decisions::StepPolicy {
        match super::approval_endpoints::held_approval_policy(self.0, handler) {
            Some(policy) => corvid_runtime::approval_decisions::StepPolicy { role: Some(policy.role), reviewers: policy.reviewers },
            None => corvid_runtime::approval_decisions::StepPolicy::default(),
        }
    }
}
