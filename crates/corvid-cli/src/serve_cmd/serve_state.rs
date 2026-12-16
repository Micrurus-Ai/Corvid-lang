//! What every handler shares.

use std::sync::Arc;

use corvid_driver::Runtime;
use corvid_ir::{IrFile, IrType};
use corvid_runtime::approval_queue::ApprovalQueueRuntime;

use super::{
    action_runs, actions, answered_calls, approved_results, browser_asset, decision_claims, durable_runs,
    held_requests, live, request_traces,
};

/// What the serve loop remembers about each in-flight approval so the
/// `/__approvals/:id/approve` handler can re-execute the original
/// agent without the client having to re-POST. Captured when an
/// `approve` boundary surfaces `ApprovalQueued` — the dispatch handler
/// already has the agent name + args at that point and just stashes
/// them under the freshly-minted approval id.
///
/// 33Q2 — `last_handler_error` carries the most recent
/// re-execution failure when an approval was granted but the
/// downstream handler errored. The approval stays `pending` so the
/// reviewer can retry without re-granting; the captured error is
/// surfaced by `GET /__approvals/<id>` and in the 500 body returned
/// by `POST /__approvals/<id>/approve` so the reviewer can decide
/// whether to retry (transient) or `/deny` (permanently broken).
/// Pre-33Q2 a 500 silently consumed the approval — the bug
/// anonymous-2026-06-04 P1.2 reported.

/// Shared, read-only serving state: the lowered app, the interpreter
/// runtime, and the approval queue the runtime's `QueueApprover` writes
/// into. All three are constructed once at startup and shared across
/// request tasks behind an `Arc`. The approval queue is also reachable
/// directly so the admin endpoints (`GET /__approvals`,
/// `GET /__approvals/<id>`) can list and fetch pending entries without
/// going through the runtime.
pub(super) struct ServeState {
    /// The private directory for uploads held on disk, opened at startup
    /// only when a route declares `@upload(..., disk_over_mb: N)`.
    pub(super) held_uploads: Option<Arc<corvid_runtime::held_upload::UploadDir>>,
    /// Where each request is recorded as its own run (`traces:`, lineage
    /// L3b); `None` for `traces: none`.
    pub(super) request_traces: Option<Arc<request_traces::RequestTraces>>,
    pub(super) action_catalog: Vec<Arc<actions::ActionEndpoint>>,
    pub(super) live_routes: live::Routes,
    /// One evaluation per distinct live query, shared by its subscribers.
    pub(super) live_queries: Arc<live::SharedQueries>,
    pub(super) live_shutdown: tokio::sync::watch::Sender<bool>,
    pub(super) page_scripts: browser_asset::PageScripts,
    pub(super) ir: Arc<IrFile>,
    /// The program's declarations, shared with streamed replies, which
    /// encode chunks after the request handler returns.
    pub(super) declared_types: Arc<Vec<IrType>>,
    pub(super) runtime: Runtime,
    pub(super) approval_queue: Arc<ApprovalQueueRuntime>,
    /// Requests held for approval, by approval id, stored beside the
    /// approval queue (durable held requests HR-1) so the transition handler
    /// can re-run the agent on `/approve` without the client re-
    /// POSTing the original request. Populated by the dispatch
    /// handlers on the queued path; drained on either `/approve`
    /// (re-executed) or `/deny` (discarded).
    pub(super) held_requests: Arc<held_requests::HeldRequests>,
    /// What each approved request returned, for the person who asked.
    pub(super) approved_results: Arc<approved_results::ApprovedResults>,
    /// The approvals a reviewer's decision is being made on right now, so
    /// a held request runs for one decision only.
    pub(super) decision_claims: Arc<decision_claims::DecisionClaims>,
    /// Who this server is when it begins a decision in the approval
    /// queue's store, which other servers on the same data directory read.
    pub(super) decider: Arc<corvid_runtime::approval_decider::ApprovalDecider>,
    /// The data directory the approval queue is kept in, where another
    /// server's decider is found alive or gone; `None` for a queue in
    /// this process's memory.
    pub(super) approvals_dir: Option<std::path::PathBuf>,
    /// Action runs a caller follows with `Prefer: respond-async` (live
    /// fan-out progress FP-2), by run ID.
    pub(super) action_runs: action_runs::Runs,
    /// The program's durable action runs and their queue (durable action
    /// runs DR-2), when it has a durable action.
    pub(super) durable_runs: Option<Arc<durable_runs::DurableRuns>>,
    /// Every action call made for a signed-in person, with its confirmation,
    /// approval and execution kept apart (agent activity AA-1). Durable in
    /// the data directory.
    pub(super) activity: Arc<corvid_runtime::activity::ActivityStore>,
    /// Kept answers for retried action calls (RA-1), opened only when a
    /// server declares `retries answered for:`.
    pub(super) answered_calls: Option<Arc<answered_calls::AnsweredCalls>>,
    /// The Application Contract JSON, served at `/.well-known/corvid`
    /// so clients + tooling discover the surface from the live backend
    /// (slice 51r). `{}` when the contract could not be built.
    pub(super) contract_json: String,
    /// The OpenAPI 3.1 JSON, served at `/openapi.json` (slice 51r).
    pub(super) openapi_json: String,
    /// The shared auth configuration (slice 52f) — the SAME
    /// `AuthContext` the `/auth/...` login routes use, so app-route
    /// enforcement and the login surface resolve sessions against one
    /// store. `None` when the program declares no `identity` block.
    pub(super) auth_context: Option<Arc<crate::serve_auth::context::AuthContext>>,
}
