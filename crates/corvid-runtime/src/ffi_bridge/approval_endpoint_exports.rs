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
//! A person's browser is answered with the pages `corvid serve` shows
//! (`crate::approval_pages`, `browser_answers::approval_page`): the list of
//! what waits, one approval, and what a decision made from the page did.
//! Every JSON answer is the same as `corvid serve`'s.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use super::held_run_exports::{GrantSeen, HeldCheck, HeldOutcome, HeldRun, GRANT_LINE, HELD_RUN_ENV, SPENT_LINE};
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
    /// The form's text, which carries its CSRF token in the reserved
    /// field, as a plain form cannot set the header.
    #[serde(default)]
    form_body: Option<String>,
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
    let mut request: ApprovalsRequest = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the approvals request does not read: {error}")));
    let browser = crate::browser_answers::accepts_page(request.accept.as_deref());
    // A form from the reviewer's page carries its token in the reserved
    // field; a program sends the header. The one check reads either.
    if request.form && request.credentials.csrf_header.is_none() {
        request.credentials.csrf_header = request.form_body.as_deref().and_then(super::action_endpoint_exports::form_csrf_token);
    }
    // A program that signs no one in has no reviewer and no requester: a
    // read is refused as any signed-in route is, and a decision as
    // `corvid serve` refuses one with no sign-in.
    if table.identity.is_none() && matches!(request.action.as_str(), "list" | "read") {
        answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED);
    }
    let server = Deciding::open(table);
    let id = || request.id.clone().unwrap_or_else(|| stop(format!("internal compiler error: an approvals `{}` names no approval", request.action)));
    match request.action.as_str() {
        "list" => {
            let reviewer = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: vec![APPROVALS_DECIDE_PERMISSION.to_string()] };
            let caller = authorize(table, &reviewer, "GET /__approvals", request.credentials.clone());
            if !browser {
                answered(decisions::list(&server, &caller.actor.tenant_id));
            }
            match crate::approval_pages::waiting_rows(&server.queue, Some(&session_store()), &caller.actor.id, &caller.actor.tenant_id) {
                Ok(waiting) => {
                    let cookie = request.credentials.cookie.unwrap_or_default();
                    let csrf = crate::route_policy::cookie_value(&cookie, crate::route_policy::CSRF_COOKIE);
                    page(200, crate::approval_pages::list_page(&waiting, &caller.actor.display_name, csrf.as_deref(), now_ms()))
                }
                Err(error) => answered(decisions::store_failure(&server, "GET /__approvals", "approval_queue_list_failed", &error, json!({}))),
            }
        }
        "read" => {
            let id = id();
            let signed_in = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
            let caller = authorize(table, &signed_in, &format!("GET /__approvals/{id}"), request.credentials);
            let (reader, answer) = decisions::read(&server, &session_store(), &caller.actor, &caller.permissions, &id, &authorization_trace());
            // A person's browser, which "See where it stands" brought here,
            // is shown a page; a program keeps the JSON.
            match reader {
                Some(reader) if browser && answer.status == 200 => page(200, crate::browser_answers::approval_page(&answer.body, reader == decisions::Reader::Reviewer)),
                _ => answered(answer),
            }
        }
        "approve" | "deny" => {
            let id = id();
            let approving = request.action == "approve";
            let answer = match server.reviewer(table, &id, request.credentials) {
                Ok((reviewer, record)) if approving => {
                    let state = super::bridge();
                    super::wait(&state.tokio_handle(), async { decisions::approve(&server, &id, &reviewer, &record).await })
                }
                Ok((reviewer, record)) => decisions::deny(&server, &id, &reviewer, &record),
                Err(refused) => refused,
            };
            // A person's browser that decided from the page is shown what
            // happened, with the endpoint's status.
            if browser && request.form {
                let reason = http::StatusCode::from_u16(answer.status).ok().and_then(|status| status.canonical_reason()).unwrap_or("refused");
                let success = (200..300).contains(&answer.status);
                page(answer.status, crate::approval_pages::decision_page(success, reason, &answer.body, if approving { "Approved" } else { "Denied" }));
            }
            answered(answer)
        }
        other => stop(format!("internal compiler error: no approvals request `{other}`")),
    }
}

fn answered(answer: Answer) -> ! {
    answer_envelope(answer.status, answer.body)
}

/// Answer a page, `html`, with `status`.
fn page(status: u16, html: String) -> ! {
    super::route_runner_exports::send_answer(crate::sign_in::answers::SignInAnswer { status, location: None, set_cookies: Vec::new(), body: crate::sign_in::answers::SignInBody::Html(html) })
}

/// This server, as the runtime's decisions need it.
struct Deciding<'a> {
    table: &'a RouteTable,
    /// The data directory, or none when the server keeps none.
    dir: Option<PathBuf>,
    queue: Arc<ApprovalQueueRuntime>,
    results: ApprovedResults,
    held: Option<HeldRequestStore>,
    /// What the run [`DecisionServer::run`] last made spent on models, as
    /// it said, until [`DecisionServer::charge_run`] charges it.
    spent: std::sync::Mutex<Option<crate::activity::RunCost>>,
}

impl<'a> Deciding<'a> {
    /// The stores in the data directory, where `corvid serve` keeps them.
    ///
    /// A server with no data directory keeps its stores in memory, as
    /// `corvid serve` does, so nothing waits in them: a program that holds
    /// nothing for approval answers that nothing waits, and one that holds
    /// requests for approval does not start without the directory.
    fn open(table: &'a RouteTable) -> Self {
        let Some(dir) = crate::data_dir::from_environment().unwrap_or_else(|error| stop(error)) else {
            if table.holds_for_approval() {
                stop("approvals are kept under CORVID_SERVE_DATA_DIR, which is not set".into());
            }
            let queue = ApprovalQueueRuntime::open_in_memory().unwrap_or_else(|error| stop(format!("the approval queue did not open: {error}")));
            return Self { table, dir: None, queue: Arc::new(queue), results: ApprovedResults::in_memory(), held: None, spent: Default::default() };
        };
        let queue = ApprovalQueueRuntime::open(approval_store_in(&dir)).unwrap_or_else(|error| stop(format!("the approval queue did not open: {error}")));
        let results = ApprovedResults::open(&dir).unwrap_or_else(|error| stop(format!("the approved results did not open: {error}")));
        let held = HeldRequestStore::open(&dir).unwrap_or_else(|error| stop(format!("the held requests did not open: {error}")));
        Self { table, dir: Some(dir), queue: Arc::new(queue), results, held: Some(held), spent: Default::default() }
    }

    /// The verified reviewer of approval `id` and its pending record, or the
    /// refusal answered, as `corvid serve` checks them.
    fn reviewer(&self, table: &RouteTable, id: &str, credentials: Credentials) -> Result<(crate::AuthActor, ApprovalQueueRecord), Answer> {
        use crate::approval_reviewer::{reviewer_of, SignIn};
        use crate::route_policy::{cookie_value, SessionCredentials, CSRF_COOKIE, SESSION_COOKIE};
        let trace = format!("approval-authz-{}", authorization_trace());
        let refused = |refusal: crate::approval_reviewer::ReviewerRefusal| {
            if let Some(cause) = refusal.log_detail() {
                let code = refusal.public_json()["error"].as_str().unwrap_or("approval_refused").to_string();
                self.log_internal(&format!("POST /__approvals/{id}"), &code, cause);
            }
            Answer::refused(refusal)
        };
        let Some(identity) = table.identity.as_ref() else {
            let none = SessionCredentials { session: None, csrf_cookie: None, csrf_header: None };
            return reviewer_of(&self.queue, None, id, "POST", none, &trace, now_ms()).map_err(refused);
        };
        let csrf_secret = crate::sign_in::context::deployment_csrf_secret().unwrap_or_else(|reason| stop(format!("a decision cannot check CSRF tokens: {reason}")));
        let auth = session_store();
        let role_permissions = identity.role_permissions.clone();
        let cookie = credentials.cookie.unwrap_or_default();
        let session = cookie_value(&cookie, SESSION_COOKIE);
        let csrf_cookie = cookie_value(&cookie, CSRF_COOKIE);
        let given = SessionCredentials { session: session.as_deref(), csrf_cookie: csrf_cookie.as_deref(), csrf_header: credentials.csrf_header.as_deref() };
        let sign_in = SignIn { auth: &auth, role_permissions: &role_permissions, csrf_secret: &csrf_secret };
        reviewer_of(&self.queue, Some(sign_in), id, "POST", given, &trace, now_ms()).map_err(refused)
    }

    /// Start this runner again for the held request, and read what it said:
    /// its exit, its standard output and its grant lines. What it spent is
    /// kept for [`DecisionServer::charge_run`].
    fn run_held(&self, run: &HeldRun) -> Result<HeldRan, String> {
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
        // Both pipes are read as the run writes them, while its time is
        // watched here.
        let read = |pipe: Option<Box<dyn std::io::Read + Send>>| {
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                if let Some(mut pipe) = pipe {
                    let _ = pipe.read_to_end(&mut seen);
                }
                seen
            })
        };
        let stdout_reader = read(child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>));
        let stderr_reader = read(child.stderr.take().map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>));
        // The run stops itself at its route's limit. One that has not
        // stopped a moment after it is stopped here: this runner started
        // it, and the server that started this runner holds it only to the
        // widest limit any route declares, which may be none.
        let limit = self.table.held_entry_of(&run.handler).map_or(corvid_ast::RequestLimit::Undeclared, |entry| entry.limit);
        let bound = crate::request_limit::duration(limit).map(|limit| limit + crate::request_limit::RUNNER_STOP_GRACE);
        let started = std::time::Instant::now();
        let (status, stopped_late) = loop {
            match child.try_wait().map_err(|error| format!("the held request's run was lost: {error}"))? {
                Some(status) => break (status, None),
                None if bound.is_some_and(|bound| started.elapsed() >= bound) => {
                    let _ = child.kill();
                    let status = child.wait().map_err(|error| format!("the held request's run was lost: {error}"))?;
                    say!("corvid: the approved run of `{}` did not stop itself at its request's limit, so it was stopped", run.handler);
                    break (status, limit.seconds());
                }
                None => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        };
        let stdout = String::from_utf8_lossy(&stdout_reader.join().unwrap_or_default()).into_owned();
        let stderr = stderr_reader.join().unwrap_or_default();
        // What the run logged is this runner's log too; the lines that speak
        // to a server are its own and stay out of it.
        let mut grants = Vec::new();
        for line in String::from_utf8_lossy(&stderr).lines() {
            if let Some(seen) = line.strip_prefix(GRANT_LINE) {
                grants.push(seen.to_string());
            } else if let Some(spent) = line.strip_prefix(SPENT_LINE) {
                match serde_json::from_str(spent) {
                    Ok(spent) => *self.spent.lock().unwrap() = Some(spent),
                    Err(error) => say!("corvid: what the approved run spent does not read ({error}): {spent}"),
                }
            } else if ![RUN_LINE, ANSWER_LINE, RETURNED_ERROR_LINE, ACTIVITY_LINE].iter().any(|said| line.starts_with(said)) {
                say!("{line}");
            }
        }
        Ok(HeldRan { status, stdout, grants, stopped_late })
    }
}

/// What a held request's run did: how it ended, what it wrote, the grants
/// it saw, and the limit it was stopped at here, when it did not stop
/// itself.
struct HeldRan {
    status: std::process::ExitStatus,
    stdout: String,
    grants: Vec<String>,
    stopped_late: Option<u64>,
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
        // An empty queue in memory has no approval to decide, so a server
        // with no data directory never gets here.
        let dir = self.dir.as_ref().ok_or_else(|| CannotBegin::Store("no data directory keeps decisions".into()))?;
        let decider = ApprovalDecider::open(dir).map_err(CannotBegin::Store)?;
        crate::approval_decision::begin(&self.queue, &Arc::new(decider), Some(dir), id, tenant_id).map(Decision)
    }

    fn held(&self, id: &str) -> Option<Result<Held, CannotRestore>> {
        let held = match self.held.as_ref()?.get(id) {
            Ok(held) => held?,
            Err(error) => return Some(Err(CannotRestore::Store(error))),
        };
        Some(self.still_reads(&held).map(|()| held))
    }

    fn handler_of<'h>(&self, held: &'h Held) -> &'h str {
        &held.agent
    }

    fn drop_held(&self, id: &str) {
        if let Some(held) = &self.held {
            held.remove(id);
        }
    }

    fn held_failed(&self, id: &str, detail: &str) {
        if let Some(held) = &self.held {
            held.set_error(id, detail);
        }
    }

    fn hold_for_next(&self, id: &str, next_id: &str) -> Result<(), String> {
        self.held.as_ref().ok_or_else(|| "no data directory holds requests".to_string())?.carry(id, next_id)
    }

    fn last_held_error(&self, id: &str) -> Option<String> {
        self.held.as_ref()?.last_error(id)
    }

    fn step_policy(&self, handler: &str) -> decisions::StepPolicy {
        // The `@approval` the handler's entry declares, as the program was
        // built: its role for a step whose `approve` names none, and its
        // `reviewers:` rule, as `corvid serve` reads them.
        match self.table.held_entry_of(handler).and_then(|entry| entry.approval()) {
            Some(approval) => decisions::StepPolicy { role: Some(approval.policy().role.clone()), reviewers: approval.policy().reviewers },
            None => decisions::StepPolicy::default(),
        }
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
        // A run that does not start, or ends without saying, spent nothing
        // this runner knows of; a cost an earlier run said is never charged
        // again.
        self.spent.lock().unwrap().take();
        // A held upload is read back from its kept file, checked against
        // its SHA-256 first: the run never goes ahead on other bytes.
        let read = match self.dir.as_deref() {
            Some(dir) => crate::kept_uploads::read_back_all(dir, held.arguments),
            None => Ok((held.arguments, Vec::new())),
        };
        let (arguments, kept) = match read {
            Ok(read) => read,
            Err(detail) => return Ran::Failed { detail },
        };
        let run = HeldRun {
            handler: held.agent.clone(),
            arguments,
            granted: approver.calls().to_vec(),
            decided_by: approver.roles().clone(),
            next_id: approver.next_id().to_string(),
            check: false,
            kept,
            record_key: held.record_key.clone(),
        };
        let HeldRan { status, stdout, grants, stopped_late } = match self.run_held(&run) {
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
                return Ran::Answered { encoded: Ok(outcome.answered), returned_error: outcome.returned_error, page_status: outcome.page_status };
            }
        }
        // A run stopped here at its limit is answered with the sentence it
        // would have stopped itself with.
        if let Some(seconds) = stopped_late {
            return Ran::Failed { detail: crate::request_limit::late_sentence(seconds) };
        }
        // The run reached a call its record does not hold, before its last
        // approved step, and was stopped there; the decision says so, as
        // `corvid serve`'s does, and nothing is said as a failure.
        if approver.work_changed().is_some() {
            return Ran::Failed { detail: String::new() };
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

    fn reviewed(&self, id: &str, reviewer: &str, decision: crate::approval_activity::Reviewed) {
        if let Err(error) = super::action_endpoint_exports::activity_store()
            .and_then(|store| crate::approval_activity::reviewed(&store, id, reviewer, decision, now_ms()).map_err(|error| error.to_string()))
        {
            say!("corvid: the activity store failed: {error}");
        }
    }

    fn waits_for_next_step(&self, id: &str, next_id: &str) {
        if let Err(error) = super::action_endpoint_exports::activity_store()
            .and_then(|store| crate::approval_activity::waits_for_next_step(&store, id, next_id).map_err(|error| error.to_string()))
        {
            say!("corvid: the activity store failed: {error}");
        }
    }

    fn ran_after_approval(&self, id: &str, _handler: &str, ran: &Ran) {
        if let Err(error) = super::action_endpoint_exports::activity_store()
            .and_then(|store| crate::approval_activity::ran_after_approval(&store, id, ran, now_ms()).map_err(|error| error.to_string()))
        {
            say!("corvid: the activity store failed: {error}");
        }
    }

    fn charge_run(&self, id: &str) {
        let Some(spent) = self.spent.lock().unwrap().take() else { return };
        if let Err(error) = super::action_endpoint_exports::activity_store()
            .and_then(|store| crate::approval_activity::charge_run(&store, id, &spent).map_err(|error| error.to_string()))
        {
            say!("corvid: the activity store failed: {error}");
        }
    }

    fn log_internal(&self, route: &str, code: &str, cause: &str) {
        say!("corvid: {route} failed ({code}): {cause}");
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
        let arguments = held.arguments.iter().map(crate::kept_uploads::as_run_argument).collect();
        let run = HeldRun { handler: agent.clone(), arguments, granted: Vec::new(), decided_by: Default::default(), next_id: String::new(), check: true, kept: Vec::new(), record_key: None };
        let HeldRan { stdout, .. } = self.run_held(&run).map_err(CannotRestore::Store)?;
        match stdout.lines().find_map(|line| serde_json::from_str::<HeldCheck>(line).ok()) {
            Some(HeldCheck { changed: None }) => Ok(()),
            Some(HeldCheck { changed: Some(why) }) => Err(changed(format!("`{agent}`'s arguments no longer read the held values: {why}"))),
            None => Err(CannotRestore::Store("the check of the held request said nothing".into())),
        }
    }
}
