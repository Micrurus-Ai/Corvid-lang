//! A request that can wait for approval, reserved while it runs.
//!
//! The same request asked again while its approval waits joins that
//! approval before it runs ([`super::joining`]). Two of the same request
//! sent at the same moment are both running before either waits, so
//! neither finds the other there. A run therefore reserves its request
//! when it starts: one row here per request running, naming the process
//! that runs it (its runner) and the run itself. The join and the
//! reservation are one transaction, so of two of the same request that
//! start together, in one process or two, exactly one runs; the other is
//! told the request is running, waits, and then joins the approval the
//! first one reached.
//!
//! A run that holds the request is waited for even once the approval it
//! reached waits: the run is answered, and its request held with its
//! record, only after that, and the row is removed only then. A request
//! that joined before would be held in its place, with no record, and
//! approving it would do the work before the `approve` again.
//!
//! A row is removed when its run ends, however it ends
//! (`crate::request_run::StartedRun`). A row whose runner is gone, a
//! process that stopped without removing it, is taken over by the next
//! run of the same request, so a restart never leaves a request blocked.

use super::joining::join_tx;
use super::{sqlite_error, validate_value, ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use rusqlite::{params, OptionalExtension, TransactionBehavior};

pub(super) const TABLE: &str = "create table if not exists approval_requests_running (
    tenant_id text not null,
    request text not null,
    runner text not null,
    run text not null,
    since_ms integer not null,
    primary key (tenant_id, request)
);";

/// What starting the run of a request found.
#[derive(Debug, Clone, PartialEq)]
pub enum RunStartFound {
    /// The same request waits for approval: it was joined, as asking
    /// again. Nothing is to run.
    Joined(ApprovalQueueRecord),
    /// The request is reserved for this run: run it, then end the run.
    Reserved,
    /// The same request is running now, by `runner`, which is alive. Ask
    /// again once it may have ended.
    Running { runner: String, since_ms: u64 },
}

impl ApprovalQueueRuntime {
    /// Start the run `run`, by the process `runner`, of the request named
    /// `request` in `tenant_id`, asked by `requester`. In one transaction:
    /// if another run of it holds it and its runner is alive
    /// (`runner_alive`), say so; otherwise join the approval the same
    /// request waits for, if any; otherwise reserve the request for this
    /// run. A row held by a runner that is gone is taken over.
    #[allow(clippy::too_many_arguments)]
    pub fn start_run(
        &self,
        tenant_id: &str,
        requester: &str,
        request: &str,
        trace_id: &str,
        runner: &str,
        run: &str,
        runner_alive: &dyn Fn(&str) -> bool,
    ) -> Result<RunStartFound, RuntimeError> {
        validate_value("tenant id", tenant_id)?;
        let now = now_ms();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sqlite_error)?;
        // A run that holds the request is waited for first, even when the
        // approval it reached already waits: until that run is answered,
        // its request is not held with its record, and a request that
        // joined now would be held in its place, with none.
        let held: Option<(String, i64)> = tx
            .query_row(
                "select runner, since_ms from approval_requests_running where tenant_id = ?1 and request = ?2",
                params![tenant_id, request],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(sqlite_error)?;
        if let Some((holder, since_ms)) = held {
            if runner_alive(&holder) {
                return Ok(RunStartFound::Running { runner: holder, since_ms: since_ms.max(0) as u64 });
            }
        }
        if let Some(id) = join_tx(&tx, tenant_id, requester, request, trace_id, now)? {
            // A row left by a runner that is gone goes with the join.
            tx.execute("delete from approval_requests_running where tenant_id = ?1 and request = ?2", params![tenant_id, request]).map_err(sqlite_error)?;
            tx.commit().map_err(sqlite_error)?;
            drop(conn);
            let record = self.get(&id)?.ok_or_else(|| RuntimeError::Other(format!("approval `{id}` not found")))?;
            return Ok(RunStartFound::Joined(record));
        }
        tx.execute(
            "insert or replace into approval_requests_running (tenant_id, request, runner, run, since_ms) values (?1, ?2, ?3, ?4, ?5)",
            params![tenant_id, request, runner, run, now as i64],
        )
        .map_err(sqlite_error)?;
        tx.commit().map_err(sqlite_error)?;
        Ok(RunStartFound::Reserved)
    }

    /// End the run `run` of the request named `request` in `tenant_id`:
    /// the request is no longer reserved. Ending a run that does not hold
    /// it (one whose row was taken over) changes nothing.
    pub fn end_run(&self, tenant_id: &str, request: &str, run: &str) -> Result<(), RuntimeError> {
        self.conn
            .lock()
            .unwrap()
            .execute(
                "delete from approval_requests_running where tenant_id = ?1 and request = ?2 and run = ?3",
                params![tenant_id, request, run],
            )
            .map_err(sqlite_error)?;
        Ok(())
    }

    /// How many requests are reserved as running now.
    pub fn runs_in_progress(&self) -> Result<u64, RuntimeError> {
        let count: i64 = self
            .conn
            .lock()
            .unwrap()
            .query_row("select count(*) from approval_requests_running", [], |row| row.get(0))
            .map_err(sqlite_error)?;
        Ok(count.max(0) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(queue: &ApprovalQueueRuntime, runner: &str, run: &str, alive: bool) -> RunStartFound {
        queue.start_run("org-1", "hana", "the request", "trace", runner, run, &|_| alive).unwrap()
    }

    /// Of two runs of one request, the first reserves it and the second is
    /// told it is running; once the first ends, the next run reserves it.
    #[test]
    fn a_request_is_reserved_for_one_run_at_a_time() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        assert_eq!(start(&queue, "server-a", "run-1", true), RunStartFound::Reserved);
        assert!(matches!(start(&queue, "server-a", "run-2", true), RunStartFound::Running { runner, .. } if runner == "server-a"));
        // Another request, another person's or another tenant's, is not held.
        assert_eq!(queue.start_run("org-1", "hana", "another request", "trace", "server-a", "run-3", &|_| true).unwrap(), RunStartFound::Reserved);
        assert_eq!(queue.start_run("org-2", "hana", "the request", "trace", "server-a", "run-4", &|_| true).unwrap(), RunStartFound::Reserved);
        queue.end_run("org-1", "the request", "run-1").unwrap();
        assert_eq!(start(&queue, "server-a", "run-2", true), RunStartFound::Reserved);
    }

    /// A row whose runner is gone is taken over, and the run it named can
    /// no longer remove the new one.
    #[test]
    fn a_run_whose_process_is_gone_is_taken_over() {
        let queue = ApprovalQueueRuntime::open_in_memory().unwrap();
        assert_eq!(start(&queue, "server-a", "run-1", true), RunStartFound::Reserved);
        assert_eq!(start(&queue, "server-b", "run-2", false), RunStartFound::Reserved);
        queue.end_run("org-1", "the request", "run-1").unwrap();
        assert!(matches!(start(&queue, "server-c", "run-3", true), RunStartFound::Running { runner, .. } if runner == "server-b"));
        queue.end_run("org-1", "the request", "run-2").unwrap();
        assert_eq!(queue.runs_in_progress().unwrap(), 0);
    }
}
