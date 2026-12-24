//! Joining the approval of a request that already waits.
//!
//! A request is named by one text (`crate::queue_approver::request_identity`):
//! the route or action, the person and the input as sent. When the same
//! request waits for approval, in the same tenant and not yet expired,
//! asking it again joins that approval: nothing new is queued, and the
//! approval is marked asked again, with an audit event of its own.
//!
//! A server asks before it runs the request's handler
//! ([`ApprovalQueueRuntime::join_waiting`]), so a request asked again does
//! none of the work before its `approve` a second time. The `approve`
//! itself joins the same way (`create_or_join`), for two of the same
//! request that both started before either was waiting. Both go through
//! [`join_tx`], so the two cannot drift.

use super::audit::insert_audit_tx;
use super::{sqlite_error, ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use rusqlite::{params, OptionalExtension};

/// Join the approval that the request `request` waits for, in `tenant_id`
/// and not expired at `now`, as `requester` asking again: mark it asked
/// again and audit it. `None` when no such approval waits. Called inside
/// the transaction that would otherwise queue a new approval, so two of
/// the same request at once still make one.
pub(super) fn join_tx(
    tx: &rusqlite::Transaction<'_>,
    tenant_id: &str,
    requester: &str,
    request: &str,
    trace_id: &str,
    now: u64,
) -> Result<Option<String>, RuntimeError> {
    let waiting: Option<String> = tx
        .query_row(
            "select q.id from approval_queue q join approval_requests r on r.approval_id = q.id
             where r.tenant_id = ?1 and r.request = ?2 and q.status = 'pending' and q.expires_ms > ?3
             order by q.created_ms limit 1",
            params![tenant_id, request, now as i64],
            |row| row.get(0),
        )
        .optional()
        .map_err(sqlite_error)?;
    let Some(id) = waiting else { return Ok(None) };
    // Each asking is its own audit event, and an event is known by its
    // time: two askings in one millisecond are a millisecond apart.
    let last: Option<i64> = tx
        .query_row("select last_asked_ms from approval_requests where approval_id = ?1", params![id], |row| row.get(0))
        .map_err(sqlite_error)?;
    let at = last.map_or(now, |last| now.max(last.max(0) as u64 + 1));
    tx.execute(
        "update approval_requests set asked_again = asked_again + 1, last_asked_ms = ?2 where approval_id = ?1",
        params![id, at as i64],
    )
    .map_err(sqlite_error)?;
    insert_audit_tx(tx, &id, tenant_id, requester, "asked_again", "pending", "pending", Some("the same request was asked again while it waited"), trace_id, at)?;
    Ok(Some(id))
}

impl ApprovalQueueRuntime {
    /// If the request named `request` waits for approval in `tenant_id`,
    /// join it as `requester` asking again, and return that approval;
    /// otherwise change nothing and return `None`. A server calls this
    /// before it runs the request, so a request asked again while it
    /// waits runs nothing.
    pub fn join_waiting(
        &self,
        tenant_id: &str,
        requester: &str,
        request: &str,
        trace_id: &str,
    ) -> Result<Option<ApprovalQueueRecord>, RuntimeError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sqlite_error)?;
        let Some(id) = join_tx(&tx, tenant_id, requester, request, trace_id, now_ms())? else {
            return Ok(None);
        };
        tx.commit().map_err(sqlite_error)?;
        drop(conn);
        self.get(&id)?.map(Some).ok_or_else(|| RuntimeError::Other(format!("approval `{id}` not found")))
    }
}
