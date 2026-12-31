//! The calls a built server's route runner makes
//! (`docs/proposals/native-route-handlers.md`).
//!
//! The server's wrapper matches each request to a route and runs the
//! program's route runner once for it. The request is handed over in the
//! environment:
//!
//! - `CORVID_ROUTE`: the route's position in the runner's table;
//! - `CORVID_ROUTE_PATH`: a JSON object of the path's raw segments by name;
//! - `CORVID_ROUTE_QUERY`: the raw query string;
//! - standard input: the request's body, for a route that declares one.
//!
//! The runtime reads each parameter record as `corvid serve` reads it:
//! - every field's text becomes public JSON by its text shape
//!   (`request_text_json`);
//! - a query field's texts are read by its shape (`field_texts`);
//! - the record is decoded through the compiled plan.
//!
//! When the program records its runs (`traces:`), the run's first event names
//! the route, as `corvid serve` records a request (`ROUTE_REQUEST_EVENT`).
//! Once the route is selected, the runner writes a line on standard error,
//! [`RUN_LINE`] and the run's id, empty when the run records nothing; the
//! server returns the id in the `Corvid-Run` header.
//!
//! A value that is not of its type is answered as serve answers it, a 400
//! with `{"error", "detail"}` and the same words: the runner prints that body
//! and exits with [`BAD_REQUEST_EXIT`]. A handled request prints the
//! handler's answer and exits 0.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;

use corvid_public_json::UnknownFields;
use corvid_public_json::refused_input::{error_code, one_line_because, Refused, RefusedInput, Sent, WhichRules, Why};
use corvid_public_json::request_text::{field_texts, request_text_json, FieldTexts};
use corvid_types::text_parameters::{QueryFieldShape, TextShape};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::abi::CorvidString;

/// The exit status of a request the route refused before its handler ran:
/// the wrapper answers 400 with what the runner printed.
pub const BAD_REQUEST_EXIT: i32 = 3;

/// The exit status of a request whose route's policy found no signed-in
/// caller: the server answers 401 with what the runner printed.
pub const UNAUTHENTICATED_EXIT: i32 = 4;

/// The exit status of a request whose caller the route's policy refused:
/// the server answers 403 with what the runner printed.
pub const FORBIDDEN_EXIT: i32 = 5;

/// The exit status of an answer envelope: the runner printed a
/// `SignInAnswer` as one JSON envelope, whose status, `Location`,
/// `Set-Cookie`s and body the server relays. A sign-in route answers with
/// one, and so does a route that stopped on a limit
/// the program declared, with that stop's own code.
pub const ANSWER_EXIT: i32 = 6;

/// The exit status of a runner that answered an assistant's call by asking
/// the server to run an action: what it printed names the action and its
/// input, and the server runs the action's own route, `POST
/// /actions/<name>`, for the caller, then hands its answer back
/// (`assistant_endpoint_exports`).
pub const RUN_ACTION_EXIT: i32 = 7;

/// The start of the line on standard error that tells the server the run's
/// id. The server takes it out of what it logs.
pub const RUN_LINE: &str = "corvid-run: ";

/// Before the line that reports a commit the run made, as
/// [`crate::tables::TableCommit::to_json`], so the server can update the
/// live subscriptions it holds. Written only when the server asks, with
/// [`REPORT_COMMITS_ENV`].
pub const COMMITTED_LINE: &str = "corvid-committed: ";

/// Set to `1` by a server that serves live subscriptions, to have its
/// runners report each commit on a [`COMMITTED_LINE`].
pub const REPORT_COMMITS_ENV: &str = "CORVID_REPORT_COMMITS";

fn report_commit_line(commit: &crate::tables::TableCommit) {
    eprintln!("{COMMITTED_LINE}{}", commit.to_json());
}

/// The start of the line on standard error that tells the server the
/// answer on standard output is complete, followed by its length in bytes
///. The server answers then, and the run's
/// export at exit no longer delays it.
pub const ANSWER_LINE: &str = "corvid-answered: ";

/// What the compiler knows about the program's routes, by position.
#[derive(Deserialize)]
pub(super) struct RouteTable {
    routes: Vec<RouteEntry>,
    /// The program's `identity` facts, when it declares the block.
    #[serde(default)]
    pub(super) identity: Option<IdentityEntry>,
    /// Every table the program declares, which the server asks about
    /// before it listens (`CORVID_TABLES_CHECK`).
    #[serde(default)]
    checked_tables: Vec<crate::tables::DeclaredTable>,
    /// What the migrations beside the server must hold, asked after the
    /// tables are found, as `corvid serve` asks.
    #[serde(default)]
    declared_schemas: crate::tables::DeclaredSchemas,
    /// Whether the program has a prompt, for the line the server prints
    /// at start about where model answers come from.
    #[serde(default)]
    asks_a_model: bool,
    /// Each `form_for` call of the program, so a refused form comes back
    /// with its own button ([`RouteTable::forms`]).
    #[serde(default)]
    forms: Vec<FormEntry>,
    /// How long each action call's answer is kept for its retries, when
    /// the program declares `retries answered for:`.
    #[serde(default)]
    pub(super) retries_answered_ms: Option<u64>,
    /// The actions offered to assistants, as `tools/list` shows them.
    #[serde(default)]
    pub(super) assistant_tools: Vec<corvid_abi::assistant_tools::AssistantTool>,
}

/// A `form_for` call as the route table carries it: its number, what it
/// posts to, and the label the source wrote for its button.
#[derive(Deserialize)]
struct FormEntry {
    number: u32,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    route: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

impl RouteTable {
    /// The program's forms, as `corvid serve` holds them (`IrFile::forms`).
    pub(super) fn forms(&self) -> Vec<corvid_ir::IrForm> {
        self.forms
            .iter()
            .filter_map(|form| {
                let target = match (&form.action, &form.route) {
                    (Some(path), None) => corvid_ir::IrFormTarget::Action(path.clone()),
                    (None, Some(target)) => corvid_ir::IrFormTarget::Route(target.clone()),
                    _ => return None,
                };
                Some(corvid_ir::IrForm { number: form.number, target, label: form.label.clone() })
            })
            .collect()
    }

    /// The route serving the action called `name`, as its label
    /// (`POST /actions/<name>`) and its `requires`, when the program has
    /// one.
    pub(super) fn action_route(&self, name: &str) -> Option<(&str, Option<&PolicyEntry>)> {
        self.routes
            .iter()
            .find(|entry| entry.action.as_ref().is_some_and(|action| action.name() == name))
            .map(|entry| (entry.route.as_str(), entry.policy.as_ref()))
    }

    /// The action served by route `index`: its label, its `requires` and
    /// the action, when that route serves one.
    pub(super) fn action_route_at(&self, index: usize) -> Option<(&str, Option<&PolicyEntry>, &super::action_endpoint_exports::ActionEntry)> {
        let route = self.routes.get(index)?;
        Some((route.route.as_str(), route.policy.as_ref(), route.action.as_ref()?))
    }

    /// Every database a `live` entry's query reads, once each.
    pub(super) fn live_databases(&self) -> Vec<crate::tables::DeclaredDatabase> {
        let mut databases: Vec<crate::tables::DeclaredDatabase> = Vec::new();
        for name in self.routes.iter().filter_map(|entry| entry.live.as_ref()).flat_map(|live| live.databases()) {
            if databases.iter().any(|database| database.name == name) {
                continue;
            }
            match self.checked_tables.iter().find(|table| table.database.name == name) {
                Some(table) => databases.push(table.database.clone()),
                None => stop(format!("internal compiler error: a live query reads the database `{name}`, which the program does not declare")),
            }
        }
        databases
    }

    /// What entry `route` declares as a `live` query, when it is one.
    pub(super) fn live_entry(&self, route: usize) -> Option<&super::live_runner_exports::LiveEntry> {
        self.routes[route].live.as_ref()
    }

    /// Entry `route`'s policy, when it requires a signed-in caller.
    pub(super) fn signed_in_policy(&self, route: usize) -> Option<&PolicyEntry> {
        self.routes[route].policy.as_ref().filter(|policy| policy.as_ir().requires_auth())
    }

    /// Whether a route holds requests for approval, which are kept in the
    /// data directory.
    pub(super) fn holds_for_approval(&self) -> bool {
        self.routes.iter().any(|entry| entry.approval.is_some())
    }

    /// Every table the program declares.
    pub(super) fn checked_tables(&self) -> &[crate::tables::DeclaredTable] {
        &self.checked_tables
    }

    /// The decode plan text of the record the route at `index` reads from
    /// a form, when it reads one.
    pub(super) fn form_plan(&self, index: usize) -> Option<&str> {
        self.routes.get(index)?.form_plan.as_deref()
    }

    /// The position of the entry behind `@approval` whose handler is
    /// `handler`: the entry a held request for it runs.
    pub(super) fn held_entry(&self, handler: &str) -> Option<usize> {
        self.routes.iter().position(|entry| entry.approval.as_ref().is_some_and(|approval| approval.handler() == handler))
    }

    /// The entry behind `@approval` whose handler is `handler`.
    pub(super) fn held_entry_of(&self, handler: &str) -> Option<&RouteEntry> {
        self.held_entry(handler).map(|index| &self.routes[index])
    }

    /// The action called `name`, when the program has one.
    pub(super) fn action(&self, name: &str) -> Option<&super::action_endpoint_exports::ActionEntry> {
        self.routes.iter().filter_map(|entry| entry.action.as_ref()).find(|action| action.name() == name)
    }

    /// Each action the program has, with who may call it.
    pub(super) fn actions_with_policy(&self) -> impl Iterator<Item = (&super::action_endpoint_exports::ActionEntry, Option<&PolicyEntry>)> {
        self.routes.iter().filter_map(|entry| entry.action.as_ref().map(|action| (action, entry.policy.as_ref())))
    }

    /// The permissions the action called `name` names in `requires`: none
    /// when it names none, or when the program has no such action.
    pub(super) fn action_permissions(&self, name: &str) -> &[String] {
        self.routes
            .iter()
            .find(|entry| entry.action.as_ref().is_some_and(|action| action.name() == name))
            .and_then(|entry| entry.policy.as_ref())
            .map_or(&[], |policy| policy.permissions.as_slice())
    }
}

#[derive(Deserialize)]
pub(super) struct IdentityEntry {
    pub(super) role_permissions: HashMap<String, Vec<String>>,
    /// The program's whole `identity` block, which signing in reads
    ///.
    #[serde(default)]
    declaration: Option<corvid_ast::IdentityDecl>,
}

/// A route's `requires`, as the table carries it.
#[derive(Deserialize)]
pub(super) struct PolicyEntry {
    pub(super) authenticated: bool,
    pub(super) roles: Vec<String>,
    pub(super) permissions: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct RouteEntry {
    /// `METHOD /path/{param}`, for messages.
    route: String,
    path: Vec<TextField>,
    query: Option<Vec<QueryField>>,
    /// A form body's fields; a route whose body is not a form reads JSON.
    form: Option<Vec<QueryField>>,
    /// Whether the body is `Bytes`: the bytes as they arrived, whatever
    /// their media type.
    #[serde(default)]
    bytes: bool,
    /// The decode plan text of a form body's record, from which a refused
    /// form is drawn again for a browser.
    #[serde(default)]
    form_plan: Option<String>,
    /// Who may call it.
    #[serde(default)]
    policy: Option<PolicyEntry>,
    /// The action this entry serves at `POST /actions/<name>`, when it is
    /// one and not a route.
    #[serde(default)]
    pub(super) action: Option<super::action_endpoint_exports::ActionEntry>,
    /// What the entry declares with `@approval`, when it does.
    #[serde(default)]
    approval: Option<super::approval_wait_exports::ApprovalEntry>,
    /// What a `live` entry's evaluation reads, when it is one.
    #[serde(default)]
    live: Option<super::live_runner_exports::LiveEntry>,
    /// The media a route answers with (`-> image png`), when it does.
    #[serde(default)]
    media: Option<corvid_ast::MediaName>,
    /// What a returned `Err` is answered with, when the entry answers
    /// `json` and its handler declares a `Result`.
    #[serde(default)]
    returned_error: Option<crate::action_status::ReturnedErrorStatus>,
    /// The language its server's pages are written in (`page language:`),
    /// written on a page that does not say its own.
    #[serde(default)]
    page_language: Option<String>,
    /// How long its request may run, as its server, route or action
    /// declares it.
    #[serde(default = "undeclared_limit")]
    pub(super) limit: corvid_ast::RequestLimit,
    /// The route's `verified` clause, when it is a provider's signed call.
    #[serde(default)]
    verified: Option<super::webhook_delivery_exports::VerifiedEntry>,    /// The route's upload policy, when it takes `body Upload<Format>`.
    #[serde(default)]
    upload: Option<super::upload_route_exports::UploadEntry>,
}

fn undeclared_limit() -> corvid_ast::RequestLimit {
    corvid_ast::RequestLimit::Undeclared
}

impl RouteEntry {
    /// `METHOD /path`, as the entry is named in messages and records.
    pub(super) fn label(&self) -> &str {
        &self.route
    }

    /// Who may call it.
    pub(super) fn policy(&self) -> Option<&PolicyEntry> {
        self.policy.as_ref()
    }

    /// What it declares with `@approval`, when it does.
    pub(super) fn approval(&self) -> Option<&super::approval_wait_exports::ApprovalEntry> {
        self.approval.as_ref()
    }

    /// Where a refusal its handler returns says the fields were sent, by
    /// the rule `corvid serve` follows: a posted form, or else the body of
    /// a request that has one, or else the query.
    fn sent(&self) -> Sent {
        let method = self.route.split(' ').next().unwrap_or("");
        match (&self.form, method) {
            (Some(_), _) => Sent::Form,
            (None, "GET" | "DELETE" | "HEAD") => Sent::Query,
            (None, _) => Sent::Body,
        }
    }
}

#[derive(Deserialize)]
struct TextField {
    name: String,
    shape: TextShape,
}

#[derive(Deserialize)]
pub(super) struct QueryField {
    pub(super) name: String,
    pub(super) shape: QueryFieldShape,
}

/// The request this run serves.
pub(super) struct Request {
    route: usize,
    path: HashMap<String, String>,
    query: HashMap<String, Vec<String>>,
    table: RouteTable,
    /// The caller the route's policy verified, when it has one.
    pub(super) caller: Option<crate::route_policy::AuthorizedCaller>,
    /// The call, when the request is to an action.
    pub(super) action: Option<super::action_endpoint_exports::ActionCall>,
}

impl Request {
    /// The action the request calls, when its entry is one.
    pub(super) fn action_entry(&self) -> Option<&super::action_endpoint_exports::ActionEntry> {
        self.table.routes[self.route].action.as_ref()
    }

    /// Whether the request's entry `requires` a signed-in caller.
    pub(super) fn requires_sign_in(&self) -> bool {
        self.table.routes[self.route].policy.as_ref().is_some_and(|policy| policy.as_ir().requires_auth())
    }

    /// The runner's table: what the program declares beyond this entry.
    pub(super) fn table(&self) -> &RouteTable {
        &self.table
    }

    /// What the request's entry declares with `@approval`, when it does.
    pub(super) fn approval_entry(&self) -> Option<&super::approval_wait_exports::ApprovalEntry> {
        self.table.routes[self.route].approval.as_ref()
    }

    /// `METHOD /path`, as the entry is named in messages and records.
    pub(super) fn label(&self) -> &str {
        &self.table.routes[self.route].route
    }
}

static REQUEST: OnceLock<Request> = OnceLock::new();

/// The status the running entry's answer is given when it is a returned
/// `Err`, by the rule `corvid serve` answers from: its error type's
/// status, or the case's own. `None` when the answer is not one, or the
/// entry cannot return one.
pub(super) fn returned_error_status(answer: &serde_json::Value) -> Option<u16> {
    let request = REQUEST.get()?;
    request.table.routes[request.route].returned_error.as_ref()?.for_answer(answer)
}

/// The refused input the running entry's answer is given, with its status,
/// when the answer is a returned refusal (`Type.field.check(value)`), by
/// the rule `corvid serve` answers from
/// (`corvid_public_json::returned_refusal`); `sent` is how the request's
/// input was sent. `None` when the answer is not one.
pub(super) fn returned_refusal(answer: &serde_json::Value, sent: Sent) -> Option<(u16, RefusedInput)> {
    let request = REQUEST.get()?;
    let returned = request.table.routes[request.route].returned_error.as_ref()?;
    let status = returned.for_answer(answer)?;
    returned.refused_input(answer, sent).map(|refused| (status, refused))
}

/// Whether this run serves a request: the route runner selected its route.
pub(super) fn serving() -> bool {
    REQUEST.get().is_some()
}

pub(super) fn stop(message: String) -> ! {
    say!("corvid: {message}");
    super::process_end::end_process(1)
}

/// Answer the request as `corvid serve` answers a refused one, and end the
/// run.
pub(super) fn bad_request(kind: &str, detail: &str) -> ! {
    answer_refused(&json!({ "error": kind, "detail": detail }))
}

/// Print a refused request's 400 body and end the run.
pub(super) fn answer_refused(body: &Value) -> ! {
    answer_refused_text(&body.to_string())
}

/// Print a refused input's 400 body, each refused value as it was sent
/// ([`corvid_public_json::refused_input::RefusedInput::to_json_text`]),
/// and end the run.
pub(super) fn answer_refused_input(refused: &corvid_public_json::refused_input::RefusedInput) -> ! {
    answer_refused_text(&refused.to_json_text())
}

fn answer_refused_text(body: &str) -> ! {
    record_refusal(400, body.as_bytes());
    println!("{body}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    super::process_end::end_process(BAD_REQUEST_EXIT)
}

/// Answer a refusal with `status` and `body` in the envelope, recorded in
/// the run first when `status` is a refusal (4xx), as
/// [`answer_refused_text`] records a refused input's 400: an action call
/// refused for its media type or its `Idempotency-Key`. Any other status,
/// such as a store that failed, is answered without a record, as
/// `corvid serve` answers it.
pub(super) fn answer_refused_envelope(status: u16, body: Value) -> ! {
    if (400..500).contains(&status) {
        record_refusal(status, body.to_string().as_bytes());
    }
    answer_envelope(status, body)
}

/// Record in the run that the request was refused with `status`, by the
/// error code `body` names, never what was sent, as `corvid serve` records
/// it (`corvid_runtime::refused_request`). A request refused before its
/// run began has no run to record it in.
fn record_refusal(status: u16, body: &[u8]) {
    if RUN_ANNOUNCED.load(std::sync::atomic::Ordering::Acquire) {
        if let Some(bridge) = super::state::bridge_if_initialized() {
            crate::record_refused_request(&bridge.corvid_runtime(), status, body);
        }
    }
}

/// The line with a form route's media type, which the server writes ahead
/// of the form.
pub(super) fn read_media_type_line() -> String {
    use std::io::BufRead;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the request's media type could not be read: {error}")));
    line
}

/// Answer `415` when a form route's media type is not a form's, recorded
/// in the run.
fn refuse_a_form_of_another_media_type() {
    let line = match super::webhook_delivery_exports::media_type_line() {
        Some(line) => line.to_string(),
        None => read_media_type_line(),
    };
    let media_type = line.split(';').next().unwrap_or("").trim();
    if !media_type.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        use corvid_public_json::action_input_refusals::{unsupported_media_type, EXPECTED_FORM_MEDIA_TYPE};
        answer_refused_envelope(415, unsupported_media_type(EXPECTED_FORM_MEDIA_TYPE));
    }
}

pub(super) fn request() -> &'static Request {
    REQUEST.get().unwrap_or_else(|| stop("internal compiler error: a route runner read its request before selecting its route".into()))
}

/// The position of the route the request was matched to, after reading
/// the request from the environment.
///
/// # Safety
/// `table` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_select(table: CorvidString) -> i64 {
    // SAFETY: `table` is a live Corvid string, as this function's
    // `# Safety` requires.
    let table: RouteTable = serde_json::from_str(unsafe { table.as_str() })
        .unwrap_or_else(|error| stop(format!("internal compiler error: the route runner's table does not read: {error}")));
    // The private directory a server that keeps nothing asks for at start.
    super::private_dir_exports::make_when_asked();
    // A job of the server's start: end the calls of ended starts, or of
    // its own as it stops.
    super::server_start_exports::run_when_asked();
    // The server asked, once at start, whether this machine has what the
    // program's Python calls need. The runtime checked as it was built and
    // stopped this run, naming what is missing, if it does not.
    if std::env::var(super::PYTHON_CHECK_ENV).as_deref() == Ok("1") {
        super::state::not_a_run();
        super::process_end::end_process(0);
    }
    // The runner the server keeps to hold Python for every request, which
    // made the same check as it started.
    super::python_host_exports::serve_when_asked();
    // A sign-in request, or the server's check at start, is answered here
    // and ends the run.
    if std::env::var("CORVID_SIGN_IN_CHECK").ok().as_deref() == Some("1") {
        super::state::not_a_run();
        check_sign_in(&table);
    }
    if std::env::var("CORVID_DEV_SIGN_IN_CHECK").ok().as_deref() == Some("1") {
        super::state::not_a_run();
        check_dev_sign_in(&table);
    }
    if std::env::var("CORVID_TABLES_CHECK").ok().as_deref() == Some("1") {
        super::state::not_a_run();
        check_tables(&table);
    }
    super::upload_route_exports::check_when_asked();
    super::approval_wait_exports::check_kept_when_asked();
    super::webhook_delivery_exports::check_when_asked(table.routes.iter().map(|entry| (entry.route.as_str(), entry.verified.as_ref())));
    // The lines the server prints at start, in `corvid serve`'s order:
    // where model answers come from, then what it keeps.
    if std::env::var("CORVID_KEPT_STATE_LINE").ok().as_deref() == Some("1") {
        super::state::not_a_run();
        // Recorded answers and the default model, read as the runtime
        // that answers a prompt reads them (`with_model_wiring`).
        let recorded = crate::llm::answer_source::recorded_answers_for_built_program().unwrap_or_else(|reason| stop(format!("corvid: {reason}")));
        let recorded = recorded.as_ref().map(|answers| answers.dir());
        let default_model = std::env::var("CORVID_MODEL").unwrap_or_default();
        let asks_a_model = table.asks_a_model || recorded.is_some();
        if let Some(line) = crate::model_answers_line::model_answers_line(asks_a_model, recorded, &default_model) {
            println!("{line}");
        }
        // The kept-state line is said for a server that keeps its state
        // in a directory, or was told to keep nothing; a server with
        // neither was refused before it listened.
        if crate::data_dir::keeps_nothing() {
            println!("{}", crate::kept_state_line::kept_state_line(None, !table.checked_tables.is_empty()));
        } else if let Some(data_dir) = crate::data_dir::from_environment().unwrap_or_else(|error| stop(error)) {
            println!("{}", crate::kept_state_line::kept_state_line(Some(&data_dir), !table.checked_tables.is_empty()));
        }
        super::process_end::end_process(0)
    }
    // The server's `/readyz`.
    super::ready_check_exports::answer_when_asked(&table);
    // The contract the server serves at `/.well-known/corvid`.
    super::contract_check_exports::answer_when_asked();
    if std::env::var("CORVID_SIGN_IN").ok().as_deref() == Some("1") {
        answer_sign_in(&table);
    }
    // The listening runner of a program with a live route runs until its
    // server closes it.
    super::live_listen_exports::listen_when_asked(&table);
    // What an action's returned error says to a page that called it over
    // the live socket with a form.
    super::live_runner_exports::form_error_when_asked();
    // A browser's answer, when the server asks for one.
    super::browser_answer_exports::answer_when_asked(&table);
    // The person's activity feed, and the end of a call whose run was
    // stopped from outside, are answered here too.
    super::action_endpoint_exports::answer_outside_a_route(&table);
    // The approvals a reviewer lists, reads and decides.
    super::approval_endpoint_exports::answer_when_asked(&table);
    // The grants a person makes, lists and revokes.
    super::delegation_endpoint_exports::answer_when_asked(&table);
    super::assistant_endpoint_exports::answer_when_asked(&table);
    // Who may read or cancel a run, answered check after check by one
    // runner the server keeps.
    super::run_check_exports::serve_when_asked(&table);
    // A held request run again once approved, with its held arguments.
    if let Some(route) = super::held_run_exports::select(&table) {
        ROUTE_RUNNER.store(true, std::sync::atomic::Ordering::Release);
        // The approved request runs again with its whole limit.
        super::request_deadline::start(table.routes[route].limit);
        if REQUEST.set(Request { route, path: HashMap::new(), query: HashMap::new(), table, caller: None, action: None }).is_err() {
            stop("internal compiler error: a route runner selected its route twice".into());
        }
        // An approved step's run is served what the request did before.
        super::held_record_exports::bind_for_request();
        return route as i64;
    }
    let var = |name: &str| std::env::var(name).ok();
    let route = var("CORVID_ROUTE")
        .and_then(|text| text.parse::<usize>().ok())
        .filter(|route| *route < table.routes.len())
        .unwrap_or_else(|| stop("a route runner serves one request: its server sets CORVID_ROUTE to the route it matched".into()));
    let path: HashMap<String, String> = match var("CORVID_ROUTE_PATH") {
        Some(text) => serde_json::from_str(&text).unwrap_or_else(|error| stop(format!("CORVID_ROUTE_PATH is not an object of path segments: {error}"))),
        None => HashMap::new(),
    };
    let query = form_pairs(&var("CORVID_ROUTE_QUERY").unwrap_or_default(), "invalid_query");
    ROUTE_RUNNER.store(true, std::sync::atomic::Ordering::Release);
    // Its clock starts as its runner selects it (`request_deadline`).
    super::request_deadline::start(table.routes[route].limit);
    let label = table.routes[route].route.clone();
    // A live entry's authorization is answered here and ends the run; a
    // live evaluation runs as the caller its question carries.
    let live = super::live_runner_exports::answer_when_asked(&table, route, &label);
    // An action's call is read whole before its caller is checked: a form
    // may carry the CSRF token the check reads.
    let mut action = table.routes[route].action.as_ref().map(|_| super::action_endpoint_exports::read_call());
    // Whether this caller may read or cancel a run of the action is
    // answered here, and ends the process: it is not a run.
    if let (Some(call), Some(entry)) = (&action, &table.routes[route].action) {
        super::run_check_exports::answer_when_asked(&table, &label, table.routes[route].policy.as_ref(), entry, call);
    }
    // An assistant presenting a person's grant is checked by the grant,
    // whatever the action requires; any other caller by the session.
    let granted = match (&mut action, &table.routes[route].action) {
        (Some(call), Some(entry)) if call.presents_grant() => {
            Some(super::action_endpoint_exports::admit_grant(&table, entry, table.routes[route].policy.as_ref(), &label, call))
        }
        _ => None,
    };
    // A caller the route's `requires` refuses is answered before the run
    // begins, so the request is not a run and leaves no trace, as on
    // `corvid serve`; a caller let through makes it one again.
    super::state::not_a_run();
    let caller = granted.or_else(|| {
        if live {
            return None;
        }
        let policy = table.routes[route].policy.as_ref()?;
        // A route that lets anyone in reads who is signed in only when the
        // program signs people in; otherwise its server sends no
        // credentials and there is nobody to read (`reads_a_session`).
        if !reads_a_session(policy, table.identity.as_ref()) {
            return None;
        }
        let credentials = match &action {
            Some(call) => call.credentials(),
            None => read_credentials(),
        };
        if policy.as_ir().requires_auth() {
            Some(authorize(&table, policy, &label, credentials))
        } else {
            optional_caller(&table, policy, &label, credentials)
        }
    });
    super::state::a_run_after_all();
    if REQUEST.set(Request { route, path, query, table, caller, action }).is_err() {
        stop("internal compiler error: a route runner selected its route twice".into());
    }
    announce_run(&label);
    // What a request that may wait for approval does is recorded as it
    // goes, and an approved step's run is served it, as `corvid serve`
    // binds it.
    super::held_record_exports::bind_for_request();
    // A provider's signed call is checked over the bytes that arrived
    // before anything reads them, as `corvid serve` checks it.
    if let Some(verified) = request().table.routes[route].verified.as_ref() {
        super::webhook_delivery_exports::verify_delivery(&label, verified, request().table.routes[route].form.is_some());
    }
    route as i64
}

/// What a sign-in request is, as the server hands it to the runner on one
/// line of standard input: the route, its provider, its raw query, the
/// `Host`, `Origin` and `Cookie` headers, and for the development sign-in
/// page its method and the form posted to it.
#[derive(Deserialize)]
struct SignInRequest {
    route: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    origin: Option<String>,
    /// The form posted to `/auth/dev`, as it was sent.
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    provider: String,
    /// The raw query string, read as any route's query is.
    #[serde(default)]
    query_string: String,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    cookie: Option<String>,
}

/// The sign-in context the program's `identity` block and the deployment's
/// environment give, built as `corvid serve` builds it: from the durable
/// store under `CORVID_SERVE_DATA_DIR`, with each provider's credentials
/// read from the environment, refused by name when one is missing.
pub(super) fn sign_in_context(table: &RouteTable) -> Result<crate::sign_in::context::AuthContext, String> {
    sign_in_context_saying(table).map(|(ctx, _)| ctx)
}

/// [`sign_in_context`], and whether its session cookie was left unmarked
/// because the server is reached over plain HTTP on this computer.
fn sign_in_context_saying(table: &RouteTable) -> Result<(crate::sign_in::context::AuthContext, bool), String> {
    let identity = table
        .identity
        .as_ref()
        .and_then(|identity| identity.declaration.as_ref())
        .ok_or_else(|| "this program declares no `identity` block, so it signs no one in".to_string())?;
    let data_dir = crate::data_dir::from_environment()?
        .ok_or_else(|| "signing in keeps sessions under CORVID_SERVE_DATA_DIR, which is not set".to_string())?;
    // Signing in trusts what the carried configuration's `[http] trust`
    // names, as the server's runtime does.
    let trust = super::tokio_handle::carried_http_trust(crate::llm::answer_source::carried_config())?;
    let mut ctx = crate::sign_in::context::AuthContext::from_identity(identity, Some(&data_dir), crate::sign_in::dev::asked_by_the_server(), &trust)?;
    let unmarked = cookie_left_unmarked_here(&mut ctx);
    Ok((ctx, unmarked))
}

/// Leave the session cookie unmarked where the server is reached over plain
/// HTTP on this computer, by `corvid serve`'s rule, from the address the
/// server was told to listen on and its public address; say whether it was.
fn cookie_left_unmarked_here(ctx: &mut crate::sign_in::context::AuthContext) -> bool {
    use crate::sign_in::plain_http_here::{leave_the_cookie_unmarked_here, SERVER_LISTEN_ENV};
    let Ok(listen) = std::env::var(SERVER_LISTEN_ENV) else { return false };
    leave_the_cookie_unmarked_here(ctx, &listen, std::env::var("CORVID_PUBLIC_URL").ok().as_deref())
}

/// The server's check as it starts with `--dev-sign-in`: refused, with
/// `corvid serve`'s sentence and exit 1, unless the server listens on this
/// computer only (`CORVID_DEV_SIGN_IN_LISTEN`, the address it was told to
/// listen on) and `CORVID_PUBLIC_URL` names this computer. Otherwise the
/// warning a server prints, for the address it listens on
/// (`CORVID_DEV_SIGN_IN_BOUND`), on standard output, and exit 0. A program
/// that signs no one in prints nothing.
fn check_dev_sign_in(table: &RouteTable) -> ! {
    let env = |key: &str| std::env::var(key).ok();
    let listen = env("CORVID_DEV_SIGN_IN_LISTEN").unwrap_or_default();
    // The address it was told, and the one it was given for it: a name can
    // stand for another machine's address than it says.
    let bound = env("CORVID_DEV_SIGN_IN_BOUND");
    let public_url = env("CORVID_PUBLIC_URL");
    let refused = crate::sign_in::dev::refusal(&listen, public_url.as_deref()).or_else(|| crate::sign_in::dev::refusal(bound.as_deref()?, None));
    if let Some(reason) = refused {
        say!("{reason}");
        super::process_end::end_process(1)
    }
    if table.identity.as_ref().and_then(|identity| identity.declaration.as_ref()).is_some() {
        let ctx = sign_in_context(table).unwrap_or_else(|reason| stop(reason));
        let kept = ctx.dev_sign_in.as_ref().and_then(|dev| dev.kept_after_stop());
        println!("{}", crate::sign_in::dev::warning(&bound.unwrap_or(listen), kept));
    }
    super::process_end::end_process(0)
}

/// Build the sign-in context and end the run: 0 when the deployment can sign
/// people in, else 1 with the reason, so the server refuses to start rather
/// than fail at the first sign-in.
fn check_sign_in(table: &RouteTable) -> ! {
    // Every setting signing in needs and lacks, each on its own line as
    // `` `NAME` is not set: what it is ``, so the server names them all at
    // once.
    let env = |key: &str| std::env::var(key).ok();
    let mut unset: Vec<(String, String)> = Vec::new();
    if env("CORVID_SERVE_DATA_DIR").map_or(true, |dir| dir.trim().is_empty()) {
        unset.push(("CORVID_SERVE_DATA_DIR".into(), crate::data_dir::STATE_NOT_DECLARED.into()));
    }
    // Under `--dev-sign-in` a provider with no credentials is the
    // development sign-in page, as under `corvid serve`.
    let identity = table.identity.as_ref().and_then(|identity| identity.declaration.as_ref()).filter(|_| !crate::sign_in::dev::asked_by_the_server());
    if let Some(identity) = identity {
        for provider in &identity.providers {
            unset.extend(crate::sign_in::provider::missing_credentials(provider, &env));
        }
    }
    if !unset.is_empty() {
        for (name, what) in unset {
            say!("{}", crate::sign_in::provider::setting_not_set(&name, &what));
        }
        super::process_end::end_process(1)
    }
    match sign_in_context_saying(table) {
        Ok((ctx, unmarked)) => {
            // A provider sends people back to the server's public address,
            // never one taken from a request, by `corvid serve`'s rule.
            let listen = env(crate::sign_in::plain_http_here::SERVER_LISTEN_ENV).unwrap_or_default();
            let public_url = env(crate::sign_in::public_address::PUBLIC_URL_ENV);
            if let Some(reason) = crate::sign_in::public_address::refusal(!ctx.providers.is_empty(), &listen, public_url.as_deref()) {
                say!("{reason}");
                super::process_end::end_process(1)
            }
            // The server says, as it starts, when the cookie is not marked.
            if unmarked {
                println!("{}", crate::sign_in::plain_http_here::NOTE);
            }
            super::process_end::end_process(0)
        }
        Err(reason) => {
            say!("corvid: {reason}");
            super::process_end::end_process(1)
        }
    }
}

/// The server's check at start that every table the program declares is
/// in its database as declared: the questions and the words are the
/// runtime's (`TablePresence`), as under `corvid serve`, with the server's
/// own name (`CORVID_SERVER_NAME`) in the refusal. Each warning goes to
/// stderr; a refusal goes there too and ends the run with 1.
fn check_tables(table: &RouteTable) -> ! {
    let server = std::env::var("CORVID_SERVER_NAME").ok().filter(|name| !name.trim().is_empty()).unwrap_or_else(|| "this server".to_string());
    match super::start_tables::refusal(&table.checked_tables, &table.declared_schemas, &server) {
        Some(refusal) => {
            say!("{refusal}");
            super::process_end::end_process(1)
        }
        None => super::process_end::end_process(0),
    }
}

/// Answer one sign-in request through the sign-in answers `corvid serve`
/// gives (`corvid_runtime::sign_in::answers`), print the answer as one
/// JSON envelope, and end the run with [`ANSWER_EXIT`].
fn answer_sign_in(table: &RouteTable) -> ! {
    use crate::sign_in::answers;
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the sign-in request could not be read: {error}")));
    }
    let request: SignInRequest = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the sign-in request does not read: {error}")));
    let ctx = sign_in_context(table).unwrap_or_else(|reason| stop(reason));
    let host = request.host.as_deref();
    let cookie = request.cookie.as_deref();
    let mut given = form_pairs(&request.query_string, "invalid_query");
    let mut take = |name: &str| given.remove(name).and_then(|mut values| (!values.is_empty()).then(|| values.remove(0)));
    let answer = match request.route.as_str() {
        // `next`, the page to return to once signed in, as `corvid serve`
        // keeps it.
        "login" => crate::sign_in::dev::login(&ctx, &request.provider, take("next").as_deref()),
        "dev" if request.method == "POST" => {
            let posted = request.body.as_deref().unwrap_or_default();
            let fields: Vec<(String, String)> = corvid_text::form_values(posted)
                .unwrap_or_default()
                .into_iter()
                .flat_map(|(name, values)| values.into_iter().map(move |value| (name.clone(), value)))
                .collect();
            let signed_in = crate::sign_in::dev::sign_in(&ctx, host, request.origin.as_deref(), cookie, &fields);
            if let Some(said) = signed_in.said {
                say!("corvid server: {said}");
            }
            signed_in.answer
        }
        "dev" => crate::sign_in::dev::page(&ctx, take("next").as_deref(), host, request.origin.as_deref()),
        "callback" => {
            let query = answers::CallbackQuery { code: take("code"), state: take("state"), error: take("error") };
            answers::callback(&ctx, &request.provider, query, cookie)
        }
        "logout" => answers::logout(&ctx, cookie),
        "session" => answers::session(&ctx, cookie),
        other => stop(format!("internal compiler error: no sign-in route `{other}`")),
    };
    let envelope = serde_json::to_string(&answer).unwrap_or_else(|error| stop(format!("the sign-in answer does not write: {error}")));
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(envelope.as_bytes());
    let _ = out.flush();
    super::process_end::end_process(ANSWER_EXIT)
}

/// The credentials a signed-in route's request carries, on the first line
/// of standard input, ahead of any body: the server writes them there
/// rather than in the environment, where other tools could read them.
#[derive(Deserialize, Default, Clone)]
pub(super) struct Credentials {
    #[serde(default)]
    pub(super) cookie: Option<String>,
    #[serde(default)]
    pub(super) csrf_header: Option<String>,
}

/// The credentials on the first line of standard input.
fn read_credentials() -> Credentials {
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the request's credentials could not be read: {error}")));
    }
    serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the request's credentials do not read: {error}")))
}

/// Check the request's caller against the route's `policy`, as `corvid
/// serve` checks it (`corvid_runtime::route_policy`), or answer the
/// refusal and end the run.
pub(super) fn authorize(table: &RouteTable, policy: &PolicyEntry, label: &str, credentials: Credentials) -> crate::route_policy::AuthorizedCaller {
    checked_session(table, policy, label, credentials, crate::route_policy::enforce_session)
}

/// [`authorize`], giving back a refusal in place of answering it and
/// ending the process: a runner that answers many checks goes on to the
/// next (`run_check_exports::serve_when_asked`).
pub(super) fn authorize_or_refuse(table: &RouteTable, policy: &PolicyEntry, label: &str, credentials: Credentials) -> Result<crate::route_policy::AuthorizedCaller, crate::route_policy::PolicyRefusal> {
    session_checked(table, policy, label, credentials, crate::route_policy::enforce_session)
}

/// Whether a route with `policy` reads the request's session: one that
/// requires a signed-in caller always does; one that lets anyone in does
/// when the program signs people in, to say who is signed in, if anyone.
/// The built server sends a route's credentials by the same rule
/// (`server_render`, from `RunnerPolicy::requires_auth` and whether the
/// program declares an `identity` block).
fn reads_a_session(policy: &PolicyEntry, identity: Option<&IdentityEntry>) -> bool {
    policy.as_ir().requires_auth() || identity.is_some_and(IdentityEntry::signs_in)
}

/// Who is signed in, on a route that lets anyone in, as `corvid serve`
/// reads it (`corvid_runtime::route_policy::optional_session`): nobody
/// without a session, or the person; a changing request with a session and
/// no CSRF token is answered with the refusal and ends the run.
fn optional_caller(table: &RouteTable, policy: &PolicyEntry, label: &str, credentials: Credentials) -> Option<crate::route_policy::AuthorizedCaller> {
    checked_session(table, policy, label, credentials, crate::route_policy::optional_session)
}

/// The shared session `check` (`enforce_session` or `optional_session`)
/// run on the request's credentials against the program's session store
/// and the route's `policy`; a refusal is answered and ends the run.
type SessionCheck<T> = fn(
    &crate::SessionAuthRuntime,
    &std::collections::HashMap<String, Vec<String>>,
    &[u8],
    &corvid_ir::IrRoutePolicy,
    &str,
    &str,
    crate::route_policy::SessionCredentials<'_>,
    &str,
    u64,
) -> Result<T, crate::route_policy::PolicyRefusal>;

fn checked_session<T>(table: &RouteTable, policy: &PolicyEntry, label: &str, credentials: Credentials, check: SessionCheck<T>) -> T {
    session_checked(table, policy, label, credentials, check).unwrap_or_else(|refusal| answer_policy_refusal(refusal))
}

fn session_checked<T>(table: &RouteTable, policy: &PolicyEntry, label: &str, credentials: Credentials, check: SessionCheck<T>) -> Result<T, crate::route_policy::PolicyRefusal> {
    use crate::route_policy::{cookie_value, SessionCredentials, CSRF_COOKIE, SESSION_COOKIE};
    let csrf_secret = crate::sign_in::context::deployment_csrf_secret().unwrap_or_else(|reason| stop(format!("a signed-in route cannot check CSRF tokens: {reason}")));
    let auth = session_store();
    let role_permissions = table.identity.as_ref().map(|identity| identity.role_permissions.clone()).unwrap_or_default();
    let (method, route_path) = label.split_once(' ').unwrap_or(("GET", label));
    let cookie = credentials.cookie.unwrap_or_default();
    let session = cookie_value(&cookie, SESSION_COOKIE);
    let csrf_cookie = cookie_value(&cookie, CSRF_COOKIE);
    let session_credentials = SessionCredentials { session: session.as_deref(), csrf_cookie: csrf_cookie.as_deref(), csrf_header: credentials.csrf_header.as_deref() };
    check(&auth, &role_permissions, &csrf_secret, &policy.as_ir(), method, route_path, session_credentials, &authorization_trace(), now_ms())
}

/// The program's session store, under `CORVID_SERVE_DATA_DIR`: the one
/// its sign-ins were kept in, the development one for a server started
/// with `--dev-sign-in`.
pub(super) fn session_store() -> crate::SessionAuthRuntime {
    let data_dir = crate::data_dir::from_environment()
        .unwrap_or_else(|error| stop(error))
        .unwrap_or_else(|| stop("a signed-in route reads its sessions from CORVID_SERVE_DATA_DIR, which is not set".into()));
    crate::SessionAuthRuntime::open(crate::route_policy::sessions_store_in(&data_dir, crate::sign_in::dev::asked_by_the_server())).unwrap_or_else(|error| stop(format!("the session store could not be opened: {error}")))
}

/// The name one authorization decision is audited under.
pub(super) fn authorization_trace() -> String {
    let mut tag = [0u8; 16];
    let _ = corvid_crypto::fill_random(&mut tag);
    format!("route-authz-{}", corvid_hex::encode(&tag))
}

pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

impl IdentityEntry {
    /// Whether the table carries the `identity` block signing in reads.
    pub(super) fn signs_in(&self) -> bool {
        self.declaration.is_some()
    }

    /// The longest a grant may last, in seconds, when the block declares
    /// `delegation: up_to`.
    pub(super) fn delegation_cap_secs(&self) -> Option<u64> {
        self.declaration.as_ref()?.delegation.as_ref().and_then(|policy| corvid_types::delegation::cap_seconds(policy).ok())
    }
}

impl PolicyEntry {
    /// The policy as the shared check reads it.
    pub(super) fn as_ir(&self) -> corvid_ir::IrRoutePolicy {
        corvid_ir::IrRoutePolicy { authenticated: self.authenticated, roles: self.roles.clone(), permissions: self.permissions.clone() }
    }

    /// The policy as an authority check reads it.
    pub(super) fn as_requirement(&self) -> crate::RoutePolicyRequirement {
        crate::RoutePolicyRequirement { authenticated: self.authenticated, roles: self.roles.clone(), permissions: self.permissions.clone() }
    }
}

/// Print a policy's refusal and end the run with its exit status.
pub(super) fn answer_policy_refusal(refusal: crate::route_policy::PolicyRefusal) -> ! {
    println!("{}", refusal.public_json());
    use std::io::Write;
    let _ = std::io::stdout().flush();
    super::process_end::end_process(if refusal.status == 401 { UNAUTHENTICATED_EXIT } else { FORBIDDEN_EXIT })
}

/// Print an answer envelope, `status` with a JSON `body`, and end the run
/// with [`ANSWER_EXIT`]: the server relays the status and the body.
pub(super) fn answer_envelope(status: u16, body: Value) -> ! {
    answer_envelope_at(status, None, body)
}

/// [`answer_envelope`], with the `Location` the answer names.
pub(super) fn answer_envelope_at(status: u16, location: Option<String>, body: Value) -> ! {
    write_envelope(status, location, body);
    super::process_end::end_process(ANSWER_EXIT)
}

fn write_envelope(status: u16, location: Option<String>, body: Value) {
    super::request_deadline::answer_or_wait();
    let answer = crate::sign_in::answers::SignInAnswer { status, location, set_cookies: Vec::new(), body: crate::sign_in::answers::SignInBody::Json(body) };
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(serde_json::to_string(&answer).unwrap_or_default().as_bytes());
    let _ = out.flush();
}

/// The verified caller, as the handler's `actor` record, decoded through
/// its plan, or nobody, for a route that lets anyone in. It is built from
/// the session alone, never from anything else the request supplies.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the handler's `actor` type.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_actor(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe this argument's
    // type, as this function's `# Safety` requires, which is what a held
    // argument is decoded by.
    if let Some(bits) = unsafe { super::held_run_exports::next_argument(plan, plan_len, typeinfos) } {
        return bits;
    }
    let request = request();
    // Nobody signed in is `null`, which only an `Option<Caller>`, the
    // `actor` of a route that lets anyone in, decodes.
    // A live evaluation runs as the caller its authorization verified.
    let actor = match (&request.caller, super::live_runner_exports::actor()) {
        (Some(caller), _) => caller_actor(caller),
        (None, Some(actor)) => actor.clone(),
        (None, None) => Value::Null,
    };
    // SAFETY: as above.
    unsafe { super::typed_json::native_value_from_json_located(&actor, plan, plan_len, typeinfos) }.unwrap_or_else(|error| match actor {
        Value::Object(_) => stop(format!("internal compiler error: the caller does not decode as the handler's `actor`: {}", error.message())),
        _ => stop(format!("internal compiler error: the route `{}` reads a caller it does not require", request.table.routes[request.route].route)),
    })
}

/// A verified caller as the handler's `actor` record.
pub(super) fn caller_actor(caller: &crate::route_policy::AuthorizedCaller) -> Value {
    json!({
        "id": caller.actor.id,
        "tenant": caller.actor.tenant_id,
        "display_name": caller.actor.display_name,
        "roles": caller.roles,
        "permissions": caller.permissions,
    })
}

/// Root the run at the route it serves, as `corvid serve` does, and tell the
/// server the run's id. A run that records nothing announces an empty id,
/// so the server, which may wait for the announcement before it answers a
/// stream, always hears one before the handler starts.
/// Set once the request's run is announced, so a refusal after it is
/// recorded in the run (`answer_refused_text`).
static RUN_ANNOUNCED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn announce_run(label: &str) {
    RUN_ANNOUNCED.store(true, std::sync::atomic::Ordering::Release);
    if std::env::var(REPORT_COMMITS_ENV).as_deref() == Ok("1") {
        crate::tables::report_commits_with(report_commit_line);
    }
    let recording = super::state::bridge_if_initialized().map(|bridge| bridge.corvid_runtime()).filter(|runtime| runtime.tracer().is_enabled());
    let Some(runtime) = recording else {
        eprintln!("{RUN_LINE}");
        return;
    };
    let (method, route) = label.split_once(' ').unwrap_or(("", label));
    runtime.emit_host_event(crate::ROUTE_REQUEST_EVENT, json!({ "method": method, "route": route }));
    eprintln!("{RUN_LINE}{}", runtime.tracer().run_id());
}

/// Record what a request that is not a route's run did, `traces`, in a run
/// of the request, as `corvid serve` records it: the request first
/// (`method` and the declared `route`), then each event, and tell the
/// server the run's id so its answer names it. A request that did nothing
/// to record leaves no run.
pub(super) fn record_in_its_run(method: &str, route: &str, traces: Vec<(&'static str, serde_json::Value)>) {
    if traces.is_empty() {
        return;
    }
    let Some(runtime) = super::state::bridge_if_initialized().map(|bridge| bridge.corvid_runtime()) else { return };
    runtime.emit_host_event(crate::ROUTE_REQUEST_EVENT, json!({ "method": method, "route": route }));
    for (event, trace) in traces {
        runtime.emit_host_event(event, trace);
    }
    if runtime.tracer().is_enabled() {
        eprintln!("{RUN_LINE}{}", runtime.tracer().run_id());
    }
}

/// Every value under each name of form-encoded `text` (a query or a form
/// body), in order, as `corvid serve` collects them; a bad escape is a 400
/// of `kind`.
pub(super) fn form_pairs(text: &str, kind: &str) -> HashMap<String, Vec<String>> {
    corvid_text::form_values(text).unwrap_or_else(|problem| bad_request(kind, &problem))
}

/// Decode `record`, the JSON built from the request's texts, through the
/// plan, or the field it refused and why: the decoder's own reason, which
/// the one writer of a refusal's words says
/// (`corvid_public_json::refused_input::Why`).
///
/// # Safety
/// As for `corvid_json_decode_typed`.
unsafe fn decode_record(record: Value, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Result<i64, (String, Why)> {
    // SAFETY: the plan and its typeinfos are as `corvid_json_decode_typed`
    // takes them, as this function requires.
    match unsafe { super::typed_json::native_value_from_json_located(&record, plan, plan_len, typeinfos) } {
        Ok(bits) => Ok(bits),
        Err(error) => {
            let place = error.path.trim_start_matches('.').to_string();
            let field = place.split('[').next().unwrap_or("").to_string();
            Err((field, error.why))
        }
    }
}

/// The request's `path` record, decoded through its plan.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the route's `path` type.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_path(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe this argument's
    // type, as this function's `# Safety` requires, which is what a held
    // argument is decoded by.
    if let Some(bits) = unsafe { super::held_run_exports::next_argument(plan, plan_len, typeinfos) } {
        return bits;
    }
    let request = request();
    let entry = &request.table.routes[request.route];
    let mut record = serde_json::Map::new();
    for field in &entry.path {
        let raw = request
            .path
            .get(&field.name)
            .unwrap_or_else(|| bad_request("invalid_path_param", &format!("{}: missing or invalid path parameter", field.name)));
        let value = request_text_json(raw, field.shape).unwrap_or_else(|why| bad_request("invalid_path_param", &one_line_because(&field.name, &why)));
        record.insert(field.name.clone(), value);
    }
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe the `path` type,
    // as this function's `# Safety` requires.
    unsafe { decode_record(Value::Object(record), plan, plan_len, typeinfos) }
        .unwrap_or_else(|(field, why)| bad_request("invalid_path_param", &one_line_because(&field, &why)))
}

/// One field's public JSON from the form-encoded `given` texts under its
/// name, by the request-text rule (`field_texts`), or why a text is not of
/// the field's shape, for the one writer of a refusal's words to say.
pub(super) fn field_json(field: &QueryField, given: &HashMap<String, Vec<String>>) -> Result<Value, Why> {
    let texts = given.get(&field.name).map(Vec::as_slice).unwrap_or(&[]);
    let text = |shape: QueryFieldShape| match shape {
        QueryFieldShape::One(text) | QueryFieldShape::Optional(text) | QueryFieldShape::Repeated(text) => text,
    };
    let one = |raw: &str| request_text_json(raw, text(field.shape));
    Ok(match field_texts(texts, field.shape)? {
        FieldTexts::One(raw) => one(raw)?,
        FieldTexts::Absent => Value::Null,
        FieldTexts::Many(values) => Value::Array(values.iter().map(|raw| one(raw)).collect::<Result<_, _>>()?),
    })
}

/// The refusal of `field` of request text `sent`, refused for `why`, as
/// `corvid serve` writes it: the text it is about (`refused_text`), and the
/// type it holds. `is_its_type` says whether the public JSON of the field's
/// texts is a value of the field's type. `shown_as` is what a page calls the field, which its
/// entry's label says; `None` makes it from `field`.
pub(super) fn text_refused(
    field: &QueryField,
    given: &HashMap<String, Vec<String>>,
    is_its_type: impl Fn(&Value) -> bool,
    sent: Sent,
    why: Why,
    rule: &str,
    shown_as: Option<&str>,
) -> Refused {
    let repeated = matches!(field.shape, QueryFieldShape::Repeated(_));
    // One item is read as the list that holds it alone.
    let reads = |text: &str| {
        let alone = HashMap::from([(field.name.clone(), vec![text.to_string()])]);
        field_json(field, &alone).is_ok_and(|value| is_its_type(&value))
    };
    let raw = given.get(&field.name).and_then(|texts| corvid_public_json::request_text::refused_text(texts, repeated, reads));
    Refused::text_refused(sent, &field.name, why, raw, rule, shown_as)
}

/// One value read from the form-encoded `given` texts under `field`'s
/// name, decoded through the plan of its own type: an action's parameter
/// sent as a form field. Refused as a record's field is.
///
/// # Safety
/// As for `corvid_json_decode_typed`.
pub(super) unsafe fn text_value(field: &QueryField, given: &HashMap<String, Vec<String>>, kind: &str, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    let value = field_json(field, given).unwrap_or_else(|why| bad_request(kind, &one_line_because(&field.name, &why)));
    // SAFETY: the plan and its typeinfos are as `corvid_json_decode_typed`
    // takes them, as this function requires.
    match unsafe { super::typed_json::native_value_from_json_located(&value, plan, plan_len, typeinfos) } {
        Ok(bits) => bits,
        Err(error) => bad_request(kind, &one_line_because(&field.name, &error.why)),
    }
}

/// The record whose `fields` are read from form-encoded `given` texts, by
/// the request-text rule `corvid serve` reads a query or a form by
/// (`field_texts`), decoded through its plan. Every field is read, as
/// `corvid serve` reads them: a text not of its field's type, or a value
/// outside its field's rule, is refused, and the refusal of what was `sent`
/// naming each refused field, up to `MOST_REFUSED`, is the `Err`: its caller adds each
/// value a calc rule refuses, of those the reading passed over, before it
/// answers ([`super::decoded_rules::answer_refused_with_rules`]).
///
/// # Safety
/// As for `corvid_json_decode_typed`.
pub(super) unsafe fn text_record(
    fields: &[QueryField],
    given: &HashMap<String, Vec<String>>,
    sent: Sent,
    unknown: UnknownFields,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<i64, RefusedInput> {
    let kind = error_code(sent, WhichRules::BuiltIn);
    // SAFETY: the plan is as `corvid_json_decode_typed` takes it, as this
    // function requires.
    let (declared, record_name) = unsafe { super::typed_json::plan_declared(plan, plan_len) };
    // A value left to a calc rule is listed under the record's own name:
    // the rule's refusal names its field by it (`Order.sku`).
    // SAFETY: as above.
    let record_name = unsafe { super::typed_json::plan_record_name(plan, plan_len) }.unwrap_or(record_name);
    // SAFETY: as above.
    let read_plan = unsafe { super::typed_json::cached_plan(plan, plan_len) };
    let types_by_id = read_plan.types_by_id();
    // A form and a query are read by each field's JSON key, by the rule
    // `corvid serve` reads them by. The plan holds the keys and reads the
    // record by them.
    let given = &*corvid_public_json::request_names::under_their_keys(given, &declared);
    let called = |name: &str| declared.iter().find(|field| field.name == name).map_or(name, |field| field.key()).to_string();
    let fields: Vec<QueryField> = fields.iter().map(|field| QueryField { name: called(&field.name), shape: field.shape }).collect();
    let mut record = serde_json::Map::new();
    let mut refused: Vec<Refused> = Vec::new();
    for field in &fields {
        if refused.len() >= corvid_public_json::MOST_REFUSED {
            break;
        }
        let declared = declared.iter().find(|declared| declared.key() == field.name);
        // Named as the JSON decoder names it, as `corvid serve` does: a
        // choice by its declared name, an `Option<Int>` as the `Int` read.
        let type_name = declared.map(|declared| corvid_public_json::text_type_name(&declared.ty, &types_by_id)).unwrap_or_default();
        // Text not of the field's shape, or JSON not a value of its type
        // (a `Decimal`'s or a time's exact text, a choice's variant), is
        // refused at the field, as serve refuses it, so every such field
        // is listed and not only the first the whole record's decode
        // would meet.
        // SAFETY: as above; the plan knows the field's declared type.
        let why_not = |value: &Value| declared.and_then(|declared| unsafe { super::text_reads_as_its_type::why_text_is_not_its_type(plan, plan_len, &declared.ty, value) });
        let read = field_json(field, given).and_then(|value| {
            match why_not(&value) {
                Some(why) => Err(why),
                None => Ok(value),
            }
        });
        let value = match read {
            Ok(value) => value,
            Err(why) => {
                let why = why.in_a_place_held_to(declared.and_then(|declared| declared.refinement.as_ref()));
                refused.push(text_refused(field, given, |value| why_not(value).is_none(), sent, why, &type_name, declared.map(|declared| declared.shown_label()).as_deref()));
                // What places a value left to a calc rule among these.
                corvid_public_json::note_refused_so_far(refused.len());
                continue;
            }
        };
        // The field's `where` rule, checked by the one function serve's
        // reading calls, so the next field is read too. A value left to a
        // calc rule is listed, in its public JSON form, for when another
        // field is refused.
        if let Some(error) = declared.and_then(|declared| corvid_public_json::refinement_violation_in(&record_name, &corvid_public_json::request_names::path_in_request_text(&field.name), declared, &value)) {
            // The one text sent, or none for a list, which the rule
            // measures as a whole.
            let raw = if value.is_array() { None } else { given.get(&field.name).and_then(|texts| texts.first()).map(String::as_str) };
            refused.push(Refused::text_by_rule(sent, &field.name, raw, &error, declared.and_then(|declared| declared.label.as_deref())));
            corvid_public_json::note_refused_so_far(refused.len());
            continue;
        }
        record.insert(field.name.clone(), value);
    }
    // A form's fields nobody declared come last, as `corvid serve` lists
    // them; a query has none refused.
    let declares = |name: &str| fields.iter().any(|field| field.name == name);
    refused.extend(corvid_public_json::request_text::undeclared_fields(given, sent, unknown, &record_name, declares));
    refused.truncate(corvid_public_json::MOST_REFUSED);
    // `detail` is made from the list, and names the first refused field
    // as it is sent, whether or not it has a `shown as`.
    if let Some(input) = RefusedInput::new(kind, refused) {
        return Err(input);
    }
    // SAFETY: the plan and its typeinfos are as `corvid_json_decode_typed`
    // takes them, as this function requires.
    Ok(unsafe { decode_record(Value::Object(record), plan, plan_len, typeinfos) }.unwrap_or_else(|(field, why)| bad_request(kind, &one_line_because(&field, &why))))
}

/// [`text_record`] with the calc rules left to the runner: a refusal is
/// answered here, naming every value a rule refuses too, and a record
/// that read is returned for its rules to be run.
///
/// # Safety
/// As for [`text_record`].
pub(super) unsafe fn text_record_leaving_rules(
    fields: &[QueryField],
    given: &HashMap<String, Vec<String>>,
    sent: Sent,
    unknown: UnknownFields,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    not_checked: fn(&str) -> !,
) -> i64 {
    // SAFETY: the arguments are as `text_record` takes them, as this
    // function requires.
    let (read, passed) = corvid_public_json::leaving_calc_rules_and_listing_them(|| unsafe { text_record(fields, given, sent, unknown, plan, plan_len, typeinfos) });
    match read {
        Ok(bits) => bits,
        // SAFETY: the plan and its typeinfos are as `text_record` takes
        // them, as this function requires.
        Err(refused) => unsafe {
            super::decoded_rules::answer_refused_with_rules(refused, sent, &[super::decoded_rules::PassedOverIn::new(passed, plan, plan_len, typeinfos)], not_checked)
        },
    }
}

/// The request's `query` record, decoded through its plan.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the route's `query` type.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_query(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe this argument's
    // type, as this function's `# Safety` requires, which is what a held
    // argument is decoded by.
    if let Some(bits) = unsafe { super::held_run_exports::next_argument(plan, plan_len, typeinfos) } {
        return bits;
    }
    let request = request();
    let entry = &request.table.routes[request.route];
    let Some(fields) = &entry.query else {
        stop(format!("internal compiler error: the route `{}` reads a query it does not declare", entry.route))
    };
    // Decoded with its calc rules left to the runner, which runs them next.
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe the `query`
    // type, as this function's `# Safety` requires.
    let query = unsafe { text_record_leaving_rules(fields, &request.query, Sent::Query, UnknownFields::Ignore, plan, plan_len, typeinfos, super::decoded_rules::route_rule_not_checked) };
    // SAFETY: `query` is the value just decoded through this plan.
    unsafe { super::decoded_rules::hold_route_value(query, plan, plan_len, typeinfos, Sent::Query) };
    query
}

/// The request's `body`, read from standard input and decoded through its
/// plan, as `corvid serve` reads it: a form's fields by the request-text
/// rule, any other body as public JSON, whose undeclared fields are refused.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the route's `body` type.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_body(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe this argument's
    // type, as this function's `# Safety` requires, which is what a held
    // argument is decoded by.
    if let Some(bits) = unsafe { super::held_run_exports::next_argument(plan, plan_len, typeinfos) } {
        return bits;
    }
    let request = request();
    let entry = &request.table.routes[request.route];
    // An upload is read as it arrives, by the reader `corvid serve` calls.
    if let Some(upload) = &entry.upload {
        let record = super::upload_route_exports::upload_json(upload);
        // SAFETY: `plan`, `plan_len` and `typeinfos` describe the `body`
        // type, as this function's `# Safety` requires.
        return unsafe { super::typed_json::native_value_from_json(&record, plan, plan_len, typeinfos) };
    }
    // A form arrives after a line with its media type; any other type is
    // refused here, inside the run, which records why, as `corvid serve`
    // refuses it.
    if entry.form.is_some() {
        refuse_a_form_of_another_media_type();
    }
    // A verified delivery's body was read, and checked, when the route
    // was selected.
    let bytes = match super::webhook_delivery_exports::verified_body() {
        Some(verified) => verified.to_vec(),
        None => {
            let mut bytes = Vec::new();
            use std::io::Read;
            std::io::stdin().read_to_end(&mut bytes).unwrap_or_else(|error| stop(format!("the request's body could not be read: {error}")));
            bytes
        }
    };
    // `body Bytes`: the bytes exactly as they arrived, as `corvid serve`
    // hands them over, built through the plan from their JSON form.
    if entry.bytes {
        let given = Value::String(corvid_crypto::Bytes::new(&bytes).to_base64_url());
        // SAFETY: as above.
        return unsafe { super::typed_json::native_value_from_json_every_refusal(&given, plan, plan_len, typeinfos) }
            .unwrap_or_else(|error| stop(format!("internal compiler error: a `Bytes` body does not read: {error}")));
    }
    if let Some(fields) = &entry.form {
        let text = std::str::from_utf8(&bytes).unwrap_or_else(|_| bad_request("invalid_form", "form body must be UTF-8"));
        let given = form_pairs(text, "invalid_form");
        // A field nobody declared is refused, except in a verified
        // delivery, whose provider adds fields without notice.
        let unknown = if entry.verified.is_some() { UnknownFields::Ignore } else { UnknownFields::Reject };
        // SAFETY: as above.
        let form = unsafe { text_record_leaving_rules(fields, &given, Sent::Form, unknown, plan, plan_len, typeinfos, super::decoded_rules::route_rule_not_checked) };
        // SAFETY: `form` is the value just decoded through this plan.
        unsafe { super::decoded_rules::hold_route_value(form, plan, plan_len, typeinfos, Sent::Form) };
        return form;
    }
    // Read keeping each number's text, so a refused number is answered as
    // it was sent, as `corvid serve` answers it.
    let sent = corvid_public_json::sent_json::SentJson::read(&bytes).unwrap_or_else(|error| bad_request("invalid_json", &error.to_string()));
    // A body that gives a key two values is refused before it is read, as
    // `corvid serve` refuses it. Not a verified delivery's: its provider
    // writes it, and signed every byte.
    if entry.verified.is_none() {
        if let Some(refused) = corvid_public_json::action_input_refusals::keys_given_twice(sent.repeated_keys(), Sent::Body) {
            answer_refused_input(&refused);
        }
    }
    let (decoded, passed) = corvid_public_json::leaving_calc_rules_and_listing_them(|| {
        // A provider defines a webhook's body and adds fields to it without
        // notice: its declared fields are read and the rest skipped, as
        // `corvid serve` reads it. Any other body refuses an undeclared one.
        let unknown = if entry.verified.is_some() { UnknownFields::Ignore } else { UnknownFields::Reject };
        // SAFETY: `plan`, `plan_len` and `typeinfos` describe the `body`
        // type, as this function's `# Safety` requires.
        sent.reading(|json| unsafe { super::typed_json::native_value_from_json_every_refusal_reading(json, plan, plan_len, typeinfos, unknown) })
    });
    let body = match decoded {
        Ok(bits) => bits,
        // `corvid serve`'s answer to a body not of its type, from the one
        // function both servers call: the first refusal and every one,
        // with each value a calc rule refuses among them.
        // SAFETY: as above.
        Err(error) => unsafe {
            super::decoded_rules::answer_refused_with_rules(
                corvid_public_json::action_input_refusals::body_refused(&error),
                Sent::Body,
                &[super::decoded_rules::PassedOverIn::new(passed, plan, plan_len, typeinfos)],
                super::decoded_rules::route_rule_not_checked,
            )
        },
    };
    // SAFETY: `body` is the value just decoded through this plan.
    unsafe { super::decoded_rules::hold_route_value(body, plan, plan_len, typeinfos, Sent::Body) };
    body
}

/// The handler's answer, printed for the server: its public JSON, encoded
/// through the plan of the route's answer type, or a page's text as it is.
/// Returns 0.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`, `plan_len`
/// and `typeinfos` as for `corvid_json_decode_typed`; `page` is 1 for an
/// `html` route, whose answer is a `String`; `page_status` is the refusal
/// the handler returned its page with (`return status 422 <page>`), or 0.
/// An `Err` a `json` route returns is answered with the status its entry
/// in the route table gives the case (`crate::action_status`).
#[no_mangle]
pub unsafe extern "C" fn corvid_route_answered(
    value: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    page: i64,
    page_status: i64,
) -> i64 {
    // SAFETY: `value` is a live value of the plan's root type, and the plan
    // and its typeinfos are as `corvid_json_decode_typed` takes them, as
    // this function's `# Safety` requires.
    let answer = unsafe { super::typed_json::native_value_to_json(value, plan, plan_len, typeinfos) }
        .unwrap_or_else(|reason| stop(format!("the route's answer has no public JSON form: {reason}")));
    let page_status = u16::try_from(page_status).ok().filter(|status| *status != 0);
    let error_status = returned_error_status(&answer);
    let declared_error = error_status.is_some();
    // A held request's answer is its encoded result, for the runner that
    // decides its approval; a page is not dressed for a browser.
    if super::held_run_exports::running() {
        super::held_run_exports::answered(answer, declared_error, page_status);
        return 0;
    }
    // A live evaluation's answer is its rows and the frames they make.
    if let Some(text) = super::live_runner_exports::answered(&answer) {
        print_answer(&text);
        return 0;
    }
    // An answer below that ends the process ends the run's trace first,
    // with the result the generated code would have recorded after this
    // call returned (`emit_trace_run_completed`), as `corvid serve` records
    // it; the run's end is written once, so a later end adds nothing. The
    // answer is claimed before, as every answer is: a request stopped at
    // its limit first is answered and recorded as stopped, and once the
    // answer is claimed the limit no longer stops the run.
    let end_run = || {
        super::request_deadline::answer_or_wait();
        // SAFETY: as for the answer above; `value` is still alive.
        crate::native_trace::run_completed(&unsafe { super::typed_json::recorded_text(value, plan, plan_len, typeinfos) })
    };
    // A media route's bytes, checked against the format it promised.
    if let Some(promised) = REQUEST.get().and_then(|request| request.table.routes[request.route].media) {
        end_run();
        super::media_answer_exports::answer(promised, &answer);
    }
    // A route that returned a declared error is answered with its status,
    // as an action is: said before the answer is complete, which is when
    // the server answers.
    // A returned refusal is answered as a refused input is, by the one
    // writer of refusals, where the request's fields were sent.
    let sent = REQUEST.get().map(|request| request.table.routes[request.route].sent());
    if let Some((status, refused)) = sent.and_then(|sent| returned_refusal(&answer, sent)) {
        super::action_endpoint_exports::say_returned_refusal(status);
        print_answer(&refused.to_json_text());
        return 0;
    }
    if let Some(status) = error_status {
        super::action_endpoint_exports::say_returned_error(status);
    }
    let text = match (page != 0, answer) {
        (true, Value::String(mut document)) => {
            // The form-controls script, then the script that sends the
            // page's forms, by the rules `corvid serve` follows, in its
            // order; the server passes their tags.
            let tag = |name: &str| std::env::var(name).ok().filter(|tag| !tag.is_empty());
            let (events, quantity) = (tag(crate::page_scripts::EVENTS_SCRIPT_TAG_ENV), tag(crate::page_scripts::QUANTITY_SCRIPT_TAG_ENV));
            crate::page_scripts::attach_events_script(&mut document, events.as_deref(), quantity.as_deref());
            if let Ok(tag) = std::env::var(crate::page_forms::FORMS_SCRIPT_TAG_ENV) {
                crate::page_forms::attach_forms_script(&mut document, &tag);
            }
            // A part of a page finished into a whole one, unless a script
            // fetched it, as its server's headers say; then Corvid's look,
            // for a page that brings none of its own, with the values the
            // page declares, and the server's `page language:` on a page
            // that says none. A value Corvid cannot use is not put back to
            // the default: the page is not sent, as under `corvid serve`.
            let page_language = REQUEST.get().and_then(|request| request.table.routes[request.route].page_language.as_deref());
            let asked = crate::page_part::PageRequest {
                route: REQUEST.get().map_or("", |request| request.label()),
                fetched_by_a_script: std::env::var(crate::page_part::FETCH_HEADERS_ENV).is_ok_and(|given| crate::page_part::fetched_by_a_script_from_json(&given)),
            };
            if let Err(why) = crate::page_look::with_the_look_it_declares(&mut document, page_language, asked) {
                say!("corvid: {}: {why}", request().label());
                answer_text(500, format!("This page could not be shown: {why}."));
            }
            // The page's status, by the rule `corvid serve` follows: a page
            // that moves the browser on is a redirect to a program too,
            // `303` and where to, with the page still its body; a page
            // returned with a refusal is sent with it, and never moves on.
            match crate::page_answer::page_answer(page_status, &document) {
                Err(why) => {
                    say!("corvid: {}: {why}", request().label());
                    answer_text(500, format!("This page could not be shown: {why}."));
                }
                Ok(crate::page_answer::PageAnswer { status: 200, location: None }) => document,
                Ok(crate::page_answer::PageAnswer { status, location }) => {
                    end_run();
                    send_answer(crate::sign_in::answers::SignInAnswer {
                    status,
                    location,
                    set_cookies: Vec::new(),
                    body: crate::sign_in::answers::SignInBody::Html(document),
                    })
                }
            }
        }
        (_, answer) => answer.to_string(),
    };
    print_answer(&text);
    0
}

/// Print an answer envelope whose body is plain text, and end the run with
/// [`ANSWER_EXIT`].
fn answer_text(status: u16, text: String) -> ! {
    send_answer(crate::sign_in::answers::SignInAnswer { status, location: None, set_cookies: Vec::new(), body: crate::sign_in::answers::SignInBody::Text(text.into()) })
}

/// Print an answer envelope, and end the run with [`ANSWER_EXIT`].
pub(super) fn send_answer(answer: crate::sign_in::answers::SignInAnswer) -> ! {
    use std::io::Write;
    super::request_deadline::answer_or_wait();
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(serde_json::to_string(&answer).unwrap_or_default().as_bytes());
    let _ = out.flush();
    super::process_end::end_process(ANSWER_EXIT)
}

/// Print a handled request's answer and tell the server it is complete.
pub(super) fn print_answer(text: &str) {
    super::request_deadline::answer_or_wait();
    // The compiled `main` is not Rust's, so nothing flushes standard output
    // at exit: an answer without a final newline would be lost.
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
    // The answer is complete: the server may answer now, while the run
    // finishes and sends its trace.
    eprintln!("{ANSWER_LINE}{}", text.len());
}

extern "C" {
    fn corvid_release(payload: *const u8);
}

/// Whether this run is answering a stream route, set while
/// [`corvid_route_streamed`] reads the handler's stream.
static STREAMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the stream's terminal event is written; the first answer wins.
static ENDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Answer a route's stop before the program ends: a declared limit the
/// program reached, `typed`, with its own code and sentence, as `corvid
/// serve` answers it. A stream answers it, or any other failure as
/// `handler_failed`, with its `failed` event;
/// another route answers a typed stop with an answer envelope, and gives
/// the exit status the run ends with. A run that serves no route answers
/// nothing.
pub(crate) fn answer_stop(typed: Option<crate::public_failure_text::TypedStop>) -> Option<i32> {
    use std::sync::atomic::Ordering;
    // A run its person cancelled that did not finish first ended cancelled,
    // whatever stopped it, as under `corvid serve`: its record says the
    // person stopped it, and it answers the cancelled result.
    if super::run_progress_exports::cancel_requested() && !STREAMING.load(Ordering::Acquire) {
        super::action_endpoint_exports::call_stopped_by_person();
        write_envelope(crate::run_receipts::CANCELLED_STATUS, None, crate::run_receipts::cancelled_result());
        return Some(ANSWER_EXIT);
    }
    // An action's call that stops is ended on its person's record first: a
    // stream's by its `failed` event (`end_stream`), any other's here.
    if !STREAMING.load(Ordering::Acquire) {
        super::action_endpoint_exports::call_stopped(typed);
    }
    if STREAMING.load(Ordering::Acquire) {
        let body = match typed {
            Some(stop) => json!({ "error": stop.code(), "detail": stop.detail() }),
            None => {
                let (error, detail) = crate::public_failure_text::HANDLER_FAILED;
                json!({ "error": error, "detail": detail })
            }
        };
        end_stream(crate::route_stream_events::FAILED, &body.to_string());
        return None;
    }
    // A route's run that stops on a limit the program declared answers with
    // that stop's status, code and sentence, as serve answers it, rather
    // than as a failure the mapping has no code for.
    let stop = typed.filter(|_| ROUTE_RUNNER.load(Ordering::Acquire))?;
    write_envelope(stop.status(), None, json!({ "error": stop.code(), "detail": stop.detail() }));
    Some(ANSWER_EXIT)
}

/// Whether this run serves a route's request.
pub(super) fn serving_a_route() -> bool {
    ROUTE_RUNNER.load(std::sync::atomic::Ordering::Acquire) && REQUEST.get().is_some()
}

/// Whether this run serves a route, set when the route is selected.
static ROUTE_RUNNER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How many of the stream's items were written.
static SENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Write the stream's terminal event, once. An action's call is recorded
/// as ended first, so a caller who reads the event finds the record ended:
/// succeeded with the items sent, or failed with the sentence the `failed`
/// event carries, as `corvid serve` records it.
fn end_stream(event: &str, data: &str) {
    use crate::activity::StreamEnded;
    use std::io::Write;
    use std::sync::atomic::Ordering;
    // Decided before the stream's end is claimed: a stream past its limit
    // ends with the stop's event, not its own.
    super::request_deadline::answer_or_wait();
    if ENDED.swap(true, Ordering::AcqRel) {
        return;
    }
    let ended = if event == crate::route_stream_events::COMPLETED {
        StreamEnded::Completed
    } else {
        let detail = serde_json::from_str::<serde_json::Value>(data)
            .ok()
            .and_then(|body| body.get("detail").and_then(serde_json::Value::as_str).map(str::to_string))
            .unwrap_or_else(|| crate::public_failure_text::HANDLER_FAILED.1.to_string());
        StreamEnded::Failed { detail }
    };
    super::action_endpoint_exports::stream_ended(&ended, SENT.load(Ordering::Acquire));
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(crate::route_stream_events::frame(event, data).as_bytes());
    let _ = out.flush();
}

/// Answer the handler's stream as Server-Sent Events, as `corvid serve`
/// answers a route that returns `Stream<T>`:
/// each item is read as a compiled `for` reads it (`corvid_stream_next`),
/// encoded through the item type's plan, and written as a `chunk` event the
/// moment it arrives; the end is `completed`. A stream that stops writes
/// `failed` with the public answer `corvid serve` gives the stop: a
/// declared limit's own code, or `handler_failed`, and the run
/// ends with the failure's message ([`answer_stop`]).
/// The stream is not consumed: the caller releases it. Returns 0.
///
/// # Safety
/// `stream` must be a live native stream object or null; `plan`,
/// `plan_len` and `typeinfos` describe the item type; `counted` is 1 when
/// an item is a counted heap value, which is released once written.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_streamed(stream: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, counted: i64) -> i64 {
    use crate::route_stream_events::{frame, CHUNK, COMPLETED};
    use std::io::Write;
    STREAMING.store(true, std::sync::atomic::Ordering::Release);
    // An action's call is offered for undo as its stream opens; its record
    // waits for the stream's end.
    super::action_endpoint_exports::answers_a_stream();
    let send_chunk = |data: &str| {
        super::request_deadline::item_or_wait(|| {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(frame(CHUNK, data).as_bytes());
            let _ = out.flush();
        });
    };
    loop {
        let mut item = 0i64;
        // SAFETY: `stream` is a live native stream object or null, as this
        // function's `# Safety` requires, which the caller keeps alive.
        let more = unsafe { super::prompt_stream_object::corvid_stream_next(stream as *mut c_void, &mut item) };
        // A failure held for a `try` that none around the stream took.
        if let Some((message, typed)) = super::outage::held_message() {
            answer_stop(typed);
            say!("{message}");
            super::process_end::end_process(1);
        }
        if more == 0 {
            end_stream(COMPLETED, "null");
            return 0;
        }
        // SAFETY: `item` is a live item of the stream, whose type `plan`,
        // `plan_len` and `typeinfos` describe, as this function's `# Safety`
        // requires.
        let encoded = unsafe { super::typed_json::native_value_to_json(item, plan, plan_len, typeinfos) };
        if counted != 0 && item != 0 {
            // SAFETY: a counted item that is not 0 is a heap value whose
            // reference the read handed over, and it is not used again.
            unsafe { corvid_release(item as *const u8) };
        }
        match encoded {
            Ok(json) => {
                send_chunk(&json.to_string());
                SENT.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            }
            Err(reason) => {
                let (error, detail) = crate::public_failure_text::UNENCODABLE_ITEM;
                end_stream(crate::route_stream_events::FAILED, &json!({ "error": error, "detail": detail }).to_string());
                say!("corvid: a stream item did not match the route's declared item type: {reason}");
                super::process_end::end_process(1);
            }
        }
    }
}
