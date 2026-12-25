//! The run of a request that can wait for approval, started once.
//!
//! Before a server runs the handler of such a request, it starts the
//! request's run here. If the same request waits for approval, the run is
//! not started: the request joins that approval, and is answered as the
//! waiting one was. Otherwise the request is reserved for this run, by
//! its identity (`crate::queue_approver::request_identity`), in the
//! approval queue's store, so that the same request sent at the same
//! moment, to this process or another sharing the store, does not run
//! beside it: it is told to wait, asks again, and joins the approval this
//! run reaches (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
//!
//! This is the one implementation for every server: `corvid serve` calls
//! [`start`] with the runner it keeps for its life, and a server that runs
//! one process per request calls it with a runner made for that run.
//!
//! **Every exit releases the reservation.** A [`StartedRun`] removes its
//! row when it is dropped: when the run ends with a value, an error, a
//! refusal or a queued approval, and when the server stops waiting for it
//! (a caller that hung up drops the request's future). A process that
//! ends without dropping it leaves its row behind, naming a runner whose
//! lock is free; the next run of the same request takes it over. So a
//! reservation lasts at most as long as the run, or the process, that
//! holds it.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::approval_decider::ApprovalDecider;
use crate::approval_queue::{ApprovalQueueRuntime, RunStartFound};
use crate::held_upload::random_name;
use crate::queue_approver::QueueApprover;
use crate::RuntimeError;

/// How long a request whose same request is running waits before it
/// asks again.
pub const ASK_AGAIN_AFTER: Duration = Duration::from_millis(20);

/// What starting a request's run decided.
#[derive(Debug)]
pub enum RunStart {
    /// Run the request. The value keeps it reserved until it is dropped;
    /// `None` when the approver names no request, so there is nothing to
    /// reserve.
    Run(Option<StartedRun>),
    /// Do not run: answer with this, the outcome the run would have
    /// stopped with. `ApprovalQueued` when the request joined the approval
    /// that waits; `ApprovalFailed` when the store failed.
    Stop(RuntimeError),
    /// The same request is running now. Wait [`ASK_AGAIN_AFTER`] and start
    /// again.
    Wait,
}

/// A request reserved for one run. Dropping it ends the run.
pub struct StartedRun {
    queue: Arc<ApprovalQueueRuntime>,
    tenant_id: String,
    request: String,
    run: String,
    /// Kept so the runner the row names stays alive while the run is
    /// reserved, for a server that makes a runner per request.
    _runner: Arc<ApprovalDecider>,
}

/// Start the run of the request `approver` is for, by `runner`.
///
/// `data_dir` is the directory the queue is kept in, where a runner of
/// another process is found alive or gone; `None` for a queue in this
/// process's memory, which only this process's runs can hold.
pub fn start(approver: &QueueApprover, runner: &Arc<ApprovalDecider>, data_dir: Option<&Path>) -> RunStart {
    let Some((queue, requester, request, trace_id)) = approver.for_run() else { return RunStart::Run(None) };
    let run = match random_name() {
        Ok(run) => run,
        Err(why) => return RunStart::Stop(RuntimeError::ApprovalFailed(format!("the request's run could not be named: {why}"))),
    };
    let alive = |holder: &str| holder == runner.name() || data_dir.is_some_and(|dir| ApprovalDecider::is_alive(dir, holder));
    match queue.start_run(&requester.tenant_id, &requester.actor_id, request, &trace_id, runner.name(), &run, &alive) {
        Ok(RunStartFound::Joined(record)) => RunStart::Stop(RuntimeError::ApprovalQueued { approval_id: record.id }),
        Ok(RunStartFound::Running { .. }) => RunStart::Wait,
        Ok(RunStartFound::Reserved) => RunStart::Run(Some(StartedRun {
            queue: Arc::clone(queue),
            tenant_id: requester.tenant_id.clone(),
            request: request.to_string(),
            run,
            _runner: Arc::clone(runner),
        })),
        Err(e) => RunStart::Stop(RuntimeError::ApprovalFailed(format!("approval queue join failed: {e}"))),
    }
}

impl std::fmt::Debug for StartedRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartedRun").field("tenant_id", &self.tenant_id).field("request", &self.request).field("run", &self.run).finish()
    }
}

impl Drop for StartedRun {
    fn drop(&mut self) {
        if let Err(e) = self.queue.end_run(&self.tenant_id, &self.request, &self.run) {
            // The row stays until this process ends, when the next run of
            // the request takes it over; until then the same request
            // waits. Said, so it is never silent.
            eprintln!("corvid: a request's run could not be ended in the approval queue: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval_queue::ApprovalQueueRuntime;
    use crate::approvals::{ApprovalRequest, Approver};
    use crate::queue_approver::{request_identity, ApprovalQueuePolicy, ApprovalRequester};

    fn approver(queue: &Arc<ApprovalQueueRuntime>) -> QueueApprover {
        approver_naming_none(queue, "hana", "tenant-blue")
            .for_request(request_identity("POST /payouts", "hana", &[serde_json::json!({ "id": 1 })]))
    }

    /// An approver for `person` in `tenant` that names no request.
    fn approver_naming_none(queue: &Arc<ApprovalQueueRuntime>, person: &str, tenant: &str) -> QueueApprover {
        QueueApprover::new(
            queue.clone(),
            ApprovalRequester { actor_id: person.into(), tenant_id: tenant.into() },
            ApprovalQueuePolicy {
                route: "POST /payouts".into(),
                required_role: "manager".into(),
                risk_level: "payout".into(),
                data_class: "account".into(),
                expires_in_ms: 60_000,
                max_cost_usd: corvid_decimal::Decimal::parse("0").unwrap(),
                irreversible: true,
            },
        )
    }

    /// A request joins only the approval that waits for the same request,
    /// from the same person, in the same tenant. A different input, a
    /// different person, another tenant, or no request named joins
    /// nothing, runs, and leaves the waiting approval as it was.
    #[tokio::test]
    async fn only_the_same_request_from_the_same_person_and_tenant_joins() {
        let queue = Arc::new(ApprovalQueueRuntime::open_in_memory().unwrap());
        let runner = Arc::new(ApprovalDecider::alone().unwrap());
        let approver_for = |person: &str, tenant: &str, input: serde_json::Value| {
            approver_naming_none(&queue, person, tenant).for_request(request_identity("POST /payouts", person, &[input]))
        };
        let first = approver_for("hana", "tenant-blue", serde_json::json!({ "id": 7 }));
        let RunStart::Run(Some(running)) = start(&first, &runner, None) else { panic!("nothing waits yet, so it runs") };
        let req = ApprovalRequest { label: "CheckAccount".into(), args: vec![] };
        let Err(RuntimeError::ApprovalQueued { approval_id }) = first.approve(&req).await else { panic!("queued") };
        drop(running);

        match start(&approver_for("hana", "tenant-blue", serde_json::json!({ "id": 7 })), &runner, None) {
            RunStart::Stop(RuntimeError::ApprovalQueued { approval_id: joined }) => assert_eq!(joined, approval_id),
            other => panic!("the same request joins the one that waits: {other:?}"),
        }
        assert_eq!(queue.asked_again(&approval_id).unwrap(), 1);

        for (person, tenant, id, case) in [
            ("hana", "tenant-blue", 8, "a different request"),
            ("mo", "tenant-blue", 7, "a different person"),
            ("hana", "tenant-green", 7, "another tenant"),
        ] {
            match start(&approver_for(person, tenant, serde_json::json!({ "id": id })), &runner, None) {
                RunStart::Run(Some(running)) => drop(running),
                other => panic!("{case} joins nothing and runs: {other:?}"),
            }
        }
        assert!(
            matches!(start(&approver_naming_none(&queue, "hana", "tenant-blue"), &runner, None), RunStart::Run(None)),
            "no request named, nothing to join"
        );
        assert_eq!(queue.asked_again(&approval_id).unwrap(), 1, "a request that did not join changes nothing");
        assert_eq!(queue.runs_in_progress().unwrap(), 0);
    }

    /// Two of the same request at once: the first runs, the second waits;
    /// the first reaches its `approve` and ends; the second then joins the
    /// approval the first queued, and nothing is left reserved.
    #[tokio::test]
    async fn the_same_request_sent_at_once_waits_and_joins_the_first() {
        let queue = Arc::new(ApprovalQueueRuntime::open_in_memory().unwrap());
        let runner = Arc::new(ApprovalDecider::alone().unwrap());
        let (first, second) = (approver(&queue), approver(&queue));
        let RunStart::Run(Some(running)) = start(&first, &runner, None) else { panic!("the first runs") };
        assert!(matches!(start(&second, &runner, None), RunStart::Wait), "the second waits while the first runs");
        let req = ApprovalRequest { label: "CheckAccount".into(), args: vec![] };
        let Err(RuntimeError::ApprovalQueued { approval_id }) = first.approve(&req).await else { panic!("queued") };
        // The first has queued its approval but is not answered yet: its
        // request is not held, so the second must not join yet, or it
        // would be held in the first's place, without the first's record.
        assert!(matches!(start(&second, &runner, None), RunStart::Wait), "the second waits until the first is answered");
        assert_eq!(queue.asked_again(&approval_id).unwrap(), 0, "waiting is not asking again");
        drop(running);
        match start(&second, &runner, None) {
            RunStart::Stop(RuntimeError::ApprovalQueued { approval_id: joined }) => assert_eq!(joined, approval_id),
            other => panic!("the second joins the first's approval: {other:?}"),
        }
        assert_eq!(queue.runs_in_progress().unwrap(), 0);
    }

    /// A run that ends without reaching an `approve` (a value, an error, a
    /// refusal) releases the request, and the next one runs.
    #[test]
    fn a_run_that_ends_lets_the_next_run() {
        let queue = Arc::new(ApprovalQueueRuntime::open_in_memory().unwrap());
        let runner = Arc::new(ApprovalDecider::alone().unwrap());
        let RunStart::Run(Some(running)) = start(&approver(&queue), &runner, None) else { panic!("runs") };
        drop(running);
        assert!(matches!(start(&approver(&queue), &runner, None), RunStart::Run(Some(_))));
    }

    /// A run left behind by a process that is gone (its runner's lock is
    /// free) does not block the request: the next run takes it over.
    #[test]
    fn a_run_left_by_a_process_that_is_gone_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let queue = Arc::new(ApprovalQueueRuntime::open(dir.path().join("approvals.sqlite")).unwrap());
        let gone = ApprovalDecider::open(dir.path()).unwrap();
        let gone_name = gone.name().to_string();
        queue.start_run("tenant-blue", "hana", approver(&queue).for_run().unwrap().2, "trace", &gone_name, "old-run", &|_| true).unwrap();
        let here = Arc::new(ApprovalDecider::open(dir.path()).unwrap());
        assert!(matches!(start(&approver(&queue), &here, Some(dir.path())), RunStart::Wait), "a living runner's run is waited for");
        drop(gone);
        let RunStart::Run(Some(running)) = start(&approver(&queue), &here, Some(dir.path())) else { panic!("taken over") };
        drop(running);
        assert_eq!(queue.runs_in_progress().unwrap(), 0);
    }
}
