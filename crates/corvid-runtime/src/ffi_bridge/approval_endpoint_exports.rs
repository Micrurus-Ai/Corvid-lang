//! A built server's approvals: `GET /__approvals`, `GET /__approvals/<id>`,
//! `POST /__approvals/<id>/approve` and `/deny`.
//!
//! The server hands each to its runner, with [`APPROVALS_ENV`] set and the
//! request on one line of standard input, as it hands it sign-in and the
//! activity feed. The runner checks the caller as `corvid serve` does
//! (`crate::approval_reviewer::reviewer_of` for a decision, a fresh session
//! for a read) and answers from `crate::approval_decisions`, the code
//! `corvid serve` answers with, through [`Deciding`], this server's side of
//! it: the stores in its data directory, and a held request run in a run of
//! its own (`super::held_run_exports`).
//!
//! A person's browser asking for the reviewer's page or the decision page
//! is answered `501 page_answers_not_built`: the pages are `corvid serve`'s
//! for now. Every JSON answer is the same as `corvid serve`'s.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use super::held_run_exports::{GrantSeen, HeldCheck, HeldOutcome, HeldRun, GRANT_LINE, HELD_RUN_ENV};
use super::route_runner_exports::{
    answer_envelope, answer_policy_refusal, authorization_trace, authorize, now_ms, session_store, stop, Credentials, PolicyEntry, RouteTable, ANSWER_LINE,
    RUN_LINE,
};
use super::action_endpoint_exports::{ACTIVITY_LINE, RETURNED_ERROR_LINE};
use crate::approval_decider::ApprovalDecider;
use crate::approval_decision::{BegunDecision, CannotBegin};
use crate::approval_decisions::{self as decisions, Answer, CannotRestore, DecisionServer, Ran};
use crate::approval_queue::{approval_store_in, ApprovalQueueRecord, ApprovalQueueRuntime};
use crate::approval_reviewer::APPROVALS_DECIDE_PERMISSION;
use crate::approved_results::ApprovedResults;
use crate::granted_approval::GrantedApprover;
use crate::held_requests::{Held, HeldRequestStore};

/// Set, to `1`, on a runner started to answer an approvals request.
pub const APPROVALS_ENV: &str = "CORVID_APPROVALS";

/// An approvals request, as the server hands it over.
#[derive(Deserialize)]
struct ApprovalsRequest {
    /// `list`, `read`, `approve` or `deny`.
    action: String,
    /// The approval, for all but `list`.
    #[serde(default)]
    id: Option<String>,
    /// The `Accept` header, which says whether a person's browser asks.
    #[serde(default)]
    accept: Option<String>,
    /// Whether the body is a form: a person's browser deciding on the page.
    #[serde(default)]
    form: bool,
    #[serde(flatten)]
    credentials: Credentials,
}

/// Answer the approvals request, when this run is one, and end the run.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var(APPROVALS_ENV).ok().as_deref() != Some("1") {
        return;
    }
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the approvals request could not be read: {error}")));
    }
    let request: ApprovalsRequest = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the approvals request does not read: {error}")));
    let browser = crate::browser_answers::accepts_page(request.accept.as_deref());
    let deciding = matches!(request.action.as_str(), "approve" | "deny");
    if (browser && !deciding) || (browser && request.form) {
        answered(Answer {
            status: 501,
            body: json!({
                "error": "page_answers_not_built",
                "detail": "a built server answers approvals as JSON only for now: ask with `Accept: application/json`, or serve the program with `corvid serve`, which shows the approval pages",
            }),
        });
    }
    // A program that signs no one in has no reviewer and no requester.
    if table.identity.is_none() {
        answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED);
    }
    let server = Deciding::open(table);
    let id = || request.id.clone().unwrap_or_else(|| stop(format!("internal compiler error: an approvals `{}` names no approval", request.action)));
    match request.action.as_str() {
        "list" => {
            let reviewer = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: vec![APPROVALS_DECIDE_PERMISSION.to_string()] };
            let caller = authorize(table, &reviewer, "GET /__approvals", request.credentials);
            answered(decisions::list(&server, &caller.actor.tenant_id))
        }
        "read" => {
            let id = id();
            let signed_in = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
            let caller = authorize(table, &signed_in, &format!("GET /__approvals/{id}"), request.credentials);
            let (_, answer) = decisions::read(&server, &session_store(), &caller.actor, &caller.permissions, &id, &authorization_trace());
            answered(answer)
        }
        "approve" | "deny" => {
            let id = id();
            let (reviewer, record) = server.reviewer(table, &id, request.credentials);
            let answer = if request.action == "approve" {
                let state = super::bridge();
                super::wait(&state.tokio_handle(), async { decisions::approve(&server, &id, &reviewer, &record).await })
            } else {
                decisions::deny(&server, &id, &reviewer, &record)
            };
            answered(answer)
        }
        other => stop(format!("internal compiler error: no approvals request `{other}`")),
    }
}

fn answered(answer: Answer) -> ! {
    answer_envelope(answer.status, answer.body)
}

/// This server, as the runtime's decisions need it.
struct Deciding<'a> {
    table: &'a RouteTable,
    dir: PathBuf,
    queue: Arc<ApprovalQueueRuntime>,
    results: ApprovedResults,
    held: HeldRequestStore,
}

impl<'a> Deciding<'a> {
    /// The stores in the data directory, where `corvid serve` keeps them.
    fn open(table: &'a RouteTable) -> Self {
        let dir = std::env::var("CORVID_SERVE_DATA_DIR")
            .ok()
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| PathBuf::from(dir.trim()))
            .unwrap_or_else(|| stop("approvals are kept under CORVID_SERVE_DATA_DIR, which is not set".into()));
        let queue = ApprovalQueueRuntime::open(approval_store_in(&dir)).unwrap_or_else(|error| stop(format!("the approval queue did not open: {error}")));
        let results = ApprovedResults::open(&dir).unwrap_or_else(|error| stop(format!("the approved results did not open: {error}")));
        let held = HeldRequestStore::open(&dir).unwrap_or_else(|error| stop(format!("the held requests did not open: {error}")));
        Self { table, dir, queue: Arc::new(queue), results, held }
    }

    /// The verified reviewer of approval `id` and its pending record, or the
    /// refusal answered, as `corvid serve` checks them.
    fn reviewer(&self, table: &RouteTable, id: &str, credentials: Credentials) -> (crate::AuthActor, ApprovalQueueRecord) {
        use crate::approval_reviewer::{reviewer_of, SignIn};
        use crate::route_policy::{cookie_value, SessionCredentials, CSRF_COOKIE, SESSION_COOKIE};
        let csrf_secret = std::env::var("CORVID_CSRF_SECRET").ok().filter(|secret| !secret.is_empty()).unwrap_or_else(|| stop("a decision checks CSRF tokens with CORVID_CSRF_SECRET, which is not set".into()));
        let auth = session_store();
        let role_permissions = table.identity.as_ref().map(|identity| identity.role_permissions.clone()).unwrap_or_default();
        let cookie = credentials.cookie.unwrap_or_default();
        let session = cookie_value(&cookie, SESSION_COOKIE);
        let csrf_cookie = cookie_value(&cookie, CSRF_COOKIE);
        let given = SessionCredentials { session: session.as_deref(), csrf_cookie: csrf_cookie.as_deref(), csrf_header: credentials.csrf_header.as_deref() };
        let sign_in = SignIn { auth: &auth, role_permissions: &role_permissions, csrf_secret: csrf_secret.as_bytes() };
        let trace = format!("approval-authz-{}", authorization_trace());
        reviewer_of(&self.queue, Some(sign_in), id, "POST", given, &trace, now_ms()).unwrap_or_else(|refusal| {
            if let Some(cause) = refusal.log_detail() {
                let code = refusal.public_json()["error"].as_str().unwrap_or("approval_refused").to_string();
                self.log_internal(&format!("POST /__approvals/{id}"), &code, cause);
            }
            answered(Answer::refused(refusal))
        })
    }

    /// Start this runner again for the held request, and read what it said.
    fn run_held(&self, run: &HeldRun) -> Result<(std::process::ExitStatus, String, Vec<String>), String> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let exe = std::env::current_exe().map_err(|error| format!("the runner could not find itself: {error}"))?;
        let mut child = Command::new(exe)
            .env_remove(APPROVALS_ENV)
            .env_remove("CORVID_ROUTE")
            .env(HELD_RUN_ENV, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("the held request's run did not start: {error}"))?;
        let line = serde_json::to_string(run).map_err(|error| error.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = writeln!(stdin, "{line}");
        }
        let output = child.wait_with_output().map_err(|error| format!("the held request's run was lost: {error}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        // What the run logged is this runner's log too; the lines that speak
        // to a server are its own and stay out of it.
        let mut grants = Vec::new();
        for line in String::from_utf8_lossy(&output.stderr).lines() {
            if let Some(seen) = line.strip_prefix(GRANT_LINE) {
                grants.push(seen.to_string());
            } else if ![RUN_LINE, ANSWER_LINE, RETURNED_ERROR_LINE, ACTIVITY_LINE].iter().any(|said| line.starts_with(said)) {
                eprintln!("{line}");
            }
        }
        Ok((output.status, stdout, grants))
    }
}

/// A decision begun by this run, with the decider that began it, which is
/// alive for as long as this run is.
struct Decision(BegunDecision);

impl std::ops::Deref for Decision {
    type Target = BegunDecision;
    fn deref(&self) -> &BegunDecision {
        &self.0
    }
}

impl std::ops::DerefMut for Decision {
    fn deref_mut(&mut self) -> &mut BegunDecision {
        &mut self.0
    }
}

impl DecisionServer for Deciding<'_> {
    type Held = Held;
    type Decision = Decision;

    fn queue(&self) -> &ApprovalQueueRuntime {
        &self.queue
    }

    fn results(&self) -> &ApprovedResults {
        &self.results
    }

    fn begin(&self, id: &str, tenant_id: &str) -> Result<Decision, CannotBegin> {
        let decider = ApprovalDecider::open(&self.dir).map_err(CannotBegin::Store)?;
        crate::approval_decision::begin(&self.queue, &Arc::new(decider), Some(&self.dir), id, tenant_id).map(Decision)
    }

    fn held(&self, id: &str) -> Option<Result<Held, CannotRestore>> {
        let held = match self.held.get(id) {
            Ok(held) => held?,
            Err(error) => return Some(Err(CannotRestore::Store(error))),
        };
        Some(self.still_reads(&held).map(|()| held))
    }

    fn handler_of<'h>(&self, held: &'h Held) -> &'h str {
        &held.agent
    }

    fn drop_held(&self, id: &str) {
        self.held.remove(id);
    }

    fn held_failed(&self, id: &str, detail: &str) {
        self.held.set_error(id, detail);
    }

    fn last_held_error(&self, id: &str) -> Option<String> {
        self.held.last_error(id)
    }

    fn may_still_ask(&self, handler: &str, record: &ApprovalQueueRecord) -> bool {
        // Their roles are read fresh and the decision audited, as `corvid
        // serve` checks them.
        let Some(entry) = self.table.held_entry_of(handler) else { return true };
        match entry.policy() {
            Some(policy) if policy.as_ir().requires_auth() => {
                let role_permissions = self.table.identity.as_ref().map(|identity| identity.role_permissions.clone()).unwrap_or_default();
                let (_, path) = entry.label().split_once(' ').unwrap_or(("", entry.label()));
                let trace = format!("durable-run-authz-{}", authorization_trace());
                crate::route_policy::authorize_stored_actor(&session_store(), &role_permissions, &record.requester_actor_id, &record.tenant_id, &policy.as_ir(), path, &trace).is_ok()
            }
            _ => true,
        }
    }

    async fn run(&self, held: Held, approver: Arc<GrantedApprover>) -> Ran {
        let (label, arguments) = approver.call();
        let run = HeldRun { handler: held.agent.clone(), arguments: held.arguments, granted: Some((label.to_string(), arguments.to_vec())), check: false };
        let (status, stdout, grants) = match self.run_held(&run) {
            Ok(ran) => ran,
            Err(cause) => {
                self.log_internal("approved execution", "held_run_failed", &cause);
                return Ran::Failed { detail: crate::public_failure_text::HANDLER_FAILED.1.to_string() };
            }
        };
        if let Some(seen) = grants.last().and_then(|seen| serde_json::from_str::<GrantSeen>(seen).ok()) {
            seen.onto(&approver);
        }
        if status.success() {
            if let Some(outcome) = stdout.lines().find_map(|line| serde_json::from_str::<HeldOutcome>(line).ok()) {
                return Ran::Answered { encoded: Ok(outcome.answered), returned_error: outcome.returned_error };
            }
        }
        // A declared limit the run reached is answered with its own
        // sentence, as `corvid serve` answers it; any other failure with the
        // general one. The run's log has the cause.
        let detail = serde_json::from_str::<Value>(stdout.trim())
            .ok()
            .and_then(|envelope| envelope.pointer("/body/json/detail").or_else(|| envelope.pointer("/body/detail")).and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| crate::public_failure_text::HANDLER_FAILED.1.to_string());
        Ran::Failed { detail }
    }

    fn decided_answer(&self, handler: &str, status: &str, detail: Option<String>, result: Value) -> Value {
        let page = self.table.held_entry_of(handler).and_then(|entry| entry.approval()).is_some_and(|approval| approval.page());
        decisions::decided(status, detail, result, page)
    }

    fn reviewed(&self, id: &str, reviewer: &str, approved: bool) {
        if let Err(error) = super::action_endpoint_exports::activity_store()
            .and_then(|store| crate::approval_activity::reviewed(&store, id, reviewer, approved, now_ms()).map_err(|error| error.to_string()))
        {
            eprintln!("corvid: the activity store failed: {error}");
        }
    }

    fn ran_after_approval(&self, id: &str, _handler: &str, ran: &Ran) {
        if let Err(error) = super::action_endpoint_exports::activity_store()
            .and_then(|store| crate::approval_activity::ran_after_approval(&store, id, ran, now_ms()).map_err(|error| error.to_string()))
        {
            eprintln!("corvid: the activity store failed: {error}");
        }
    }

    fn log_internal(&self, route: &str, code: &str, cause: &str) {
        eprintln!("corvid: {route} failed ({code}): {cause}");
    }
}

impl Deciding<'_> {
    /// Whether the held request still reads against the program as it is
    /// now: its handler is still behind `@approval`, takes as many
    /// arguments, and each still decodes as its parameter's type.
    fn still_reads(&self, held: &Held) -> Result<(), CannotRestore> {
        let changed = |why: String| CannotRestore::Changed(why);
        let agent = &held.agent;
        let entry = self.table.held_entry_of(agent).ok_or_else(|| changed(format!("the program no longer has `{agent}`")))?;
        let takes = entry.approval().map_or(0, |approval| approval.arguments());
        if takes != held.arguments.len() {
            return Err(changed(format!("`{agent}` now takes {takes} arguments, not {}", held.arguments.len())));
        }
        let run = HeldRun { handler: agent.clone(), arguments: held.arguments.clone(), granted: None, check: true };
        let (_, stdout, _) = self.run_held(&run).map_err(CannotRestore::Store)?;
        match stdout.lines().find_map(|line| serde_json::from_str::<HeldCheck>(line).ok()) {
            Some(HeldCheck { changed: None }) => Ok(()),
            Some(HeldCheck { changed: Some(why) }) => Err(changed(format!("`{agent}`'s arguments no longer read the held values: {why}"))),
            None => Err(CannotRestore::Store("the check of the held request said nothing".into())),
        }
    }
}
