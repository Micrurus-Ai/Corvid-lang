//! `corvid serve` — run a Corvid app's `server` block over HTTP.
//!
//! Loads the app, builds the same interpreter `Runtime` `corvid run`
//! uses, and dispatches each route to its handler agent via
//! [`corvid_driver::run_ir_with_runtime`]. The route surface comes from
//! `IrFile.servers` (lowered in slice `35V2-P42-E0-serve-1`).
//!
//! Dispatch shapes:
//! - **Literal** (`E0-serve-2`): a handler that is `return
//!   <agent>(<literal args>)` — covers `/schema`, `/config`, the
//!   `/…/mock` reads, and the literal-arg auth reads. Served on the
//!   route's method.
//! - **Body** (`E0-serve-4`): a handler that is `return <agent>(body)`
//!   on a route declaring a body type. The request JSON is deserialized
//!   into the body value through the public JSON mapping (`decode_public_json`)
//!
//! Approval posture: every `approve` boundary that fires under `corvid
//! serve` creates a pending entry in the existing `ApprovalQueueRuntime`
//! flow (slice `35V2-P42-E0-serve-5`) and answers `202 Accepted` with
//! `{"approval_id": "..."}` + a `Location: /__approvals/<id>` header so
//! the client can poll `GET /__approvals/<id>` for the eventual decision.
//! This replaces the prior deny-by-default `403 approval_required`
//! posture from `E0-serve-4`: the 403 was safe but developer-unusable,
//! since every approval-gated request died at the gate with no way for
//! a reviewer to make a decision. The async-approval model lets the
//! request proceed to a reviewer/queue out of band while the HTTP
//! handler immediately surfaces a polling id. The synchronous `Approver`
//! trait shape is preserved by routing the queued state through a new
//! `RuntimeError::ApprovalQueued { approval_id }` variant (see
//! `corvid_runtime::queue_approver`); existing approver impls (StdinApprover /
//! ProgrammaticApprover) never produce this variant and need no change.
//!
//! Routes that match neither shape (path params, query types) answer
//! `501` so the gap is explicit rather than a silent `404`.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::body::Bytes;
use axum::extract::{OriginalUri, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{on, MethodFilter};
use axum::{Json, Router};
use corvid_ast::HttpMethod;
use corvid_driver::{
    compile_checked_at_path,
    load_corvid_config_for, render_all_pretty, show_warnings,
    Runtime,
};
use corvid_runtime::approval_queue::ApprovalQueueRuntime;
use corvid_runtime::approvals::ProgrammaticApprover;

mod approval_endpoints;
mod approval_reader;
mod approvals_page;
mod approve_reach;
mod action_runs;
mod durable_runs;
/// The one-call approver a held request re-runs under, the runtime's.
use corvid_runtime::granted_approval;
mod begun_decision;
mod decision_claims;
mod deciding_server;
mod durable_settings;
pub(crate) mod held_requests;
mod approved_results;
mod activity_log;
mod answer_headers;
mod actions;
mod assistant_endpoint;
mod browser_asset;
mod browser_form;
mod refused_body;
mod refused_form;
mod caller;
mod delegations;
mod live;
mod empty_segments;
mod own_origin;
mod plain_answers;
mod public_failure;
mod request_log;
mod reply;
mod request_traces;
mod route_table;
mod route_stream;
mod run_route;
mod serve_state;
mod upload_body;
mod webhook;
use approval_endpoints::{
    approve_approval, deny_approval, get_approval, list_approvals,
};
use approve_reach::{agent_body_contains_approve, approval_gated};
use browser_asset::browser_asset;
use caller::{
    authorize_stored_actor, authorized_caller, cookie_value, enforce_grant, enforce_route_policy,
    stub_actor_value, EnforcedRouteActor,
};
use durable_settings::durable_run_settings;
use plain_answers::{bad_request, no_route};
use reply::{
    approval_queued_id, capture_pending_invocation_if_queued, finish, reply_encoding, ReplyEncoding,
};
use route_table::{bind_path, corvid_route_to_axum_path, http_routes, method_filter, RouteMeta, RouteUploadPolicy};
use run_route::{answer_in_its_run, open_request_run, start_or_join, run_route, runtime_in_run, with_run_header};
use serve_state::ServeState;
use upload_body::RouteRequestBody;

pub(crate) fn cmd_serve(
    file: &Path,
    listen: &str,
    tools_cdylib: Option<&Path>,
    mode: Option<&str>,
    access_log: bool,
    dev_sign_in: bool,
    for_tests: bool,
) -> Result<u8> {
    let connector_mode = crate::run_cmd::parse_connector_mode(mode)?;
    let source =
        std::fs::read_to_string(file).with_context(|| format!("read {}", file.display()))?;
    let config = load_corvid_config_for(file);
    // Compiled as `corvid check` checks it, so the server shows the same
    // warnings on stderr, once, before it listens or beside the errors that
    // stop it. A warning never stops a serve. The program is compiled once,
    // at start, so they are shown once.
    let (checked, ir) = compile_checked_at_path(&source, file, config.as_ref());
    show_warnings(&checked.warnings, file, &source);
    let Some(ir) = ir else {
        eprint!("{}", render_all_pretty(&checked.diagnostics, file, &source));
        return Ok(1);
    };
    if ir.servers.is_empty() && ir.actions.is_empty() {
        eprintln!("error: no `server` block or `action` found in {}", file.display());
        return Ok(1);
    }

    // Contract Closure (slice 52b): the running backend proves it
    // implements its own contract, or it refuses to start. Any public
    // route the contract advertises but the interpreter tier cannot yet
    // execute — a streaming/upload/pagination boundary type, or a
    // `requires` policy with no authorization enforcement — is a startup
    // error (E5204) naming the element, never a silent runtime 501.
    let identity = declared_identity(&source);
    let mut capabilities = corvid_driver::RuntimeCapabilities::interpreter_tier();
    capabilities.live_subscriptions = identity.is_some();
    let closure_gaps = corvid_driver::check_contract_closure(&ir, capabilities);
    if !closure_gaps.is_empty() {
        eprintln!(
            "error: {} is not contract-closed — {} route(s) the contract advertises \
             cannot be executed by this runtime yet:",
            file.display(),
            closure_gaps.len()
        );
        for gap in &closure_gaps {
            eprintln!("  {}", gap.message());
        }
        return Ok(1);
    }

    // A setting that promised a protection it never gave is refused by
    // name, as a built server refuses it: starting without a word would
    // leave its operator believing the server is guarded.
    let retired = corvid_runtime::retired_settings::set_in_environment();
    if !retired.is_empty() {
        eprintln!("error: {}", corvid_runtime::retired_settings::CANNOT_START);
        for line in retired {
            eprintln!("  {line}");
        }
        return Ok(1);
    }

    // A test switch replaces the model, a tool or an approval with a
    // stand-in. `corvid serve` is what a deployment runs, so it honours one
    // only when started with `--for-tests`, and then says which, once.
    // Started with one set and without the flag, it refuses by name: an
    // operator who set it believes the server answers from a stand-in.
    let switches = match corvid_runtime::test_switches::decide(&corvid_runtime::test_switches::MadeFor::serve(for_tests)) {
        Ok(switches) => switches,
        Err(refusal) => {
            eprintln!("error: {refusal}");
            return Ok(corvid_driver::refused::REFUSED_STATUS);
        }
    };
    switches.say_line_once();

    // Slice 52f: durable persistence is OPT-IN via an explicit data
    // directory (`CORVID_SERVE_DATA_DIR`). When set, the approval queue,
    // sessions, and external identities persist there and survive a
    // restart; when unset, they stay in-memory (a dev restart fails
    // closed — pending approvals and sessions are simply gone). Where
    // sensitive auth/approval data lives is the operator's explicit
    // choice, never a silent hardcoded path.
    let data_dir = match serve_data_dir() {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("error: {err}");
            return Ok(1);
        }
    };

    // Slice 52e: if the program declares an `identity` block, resolve its
    // login surface (providers, provisioning policy, cookie posture,
    // client credentials) BEFORE binding the listener. A consequential
    // gap — a provider whose credentials or discovery cannot be resolved
    // — refuses to start rather than mounting a login route that half
    // works. The identity block is not lowered into IR, so read it from
    // the AST (the source already compiled cleanly above).
    let identity_encryption = identity
        .as_ref()
        .and_then(|identity| identity.encryption.clone().map(|encryption| (identity.name.name.clone(), encryption)));
    // `--dev-sign-in` signs anyone in as any role, so it is refused
    // before anything is served unless the server is reachable from this
    // computer only.
    if dev_sign_in {
        let public_url = std::env::var("CORVID_PUBLIC_URL").ok();
        if let Some(reason) = crate::serve_auth::dev_sign_in::refusal(listen, public_url.as_deref()) {
            eprintln!("error: {reason}");
            return Ok(1);
        }
        if identity.is_none() {
            eprintln!("corvid serve: `--dev-sign-in` has nothing to do: {} declares no `identity` block", file.display());
        }
    }
    let mut cookie_left_unmarked = false;
    let auth_context = match identity {
        // Signing in trusts what the project's `[http] trust` names, as
        // every other call the server makes does.
        Some(identity) => match corvid_driver::load_http_trust(file).and_then(|trust| {
            crate::serve_auth::context::AuthContext::from_identity(&identity, data_dir.as_deref(), dev_sign_in, &trust)
        }) {
            Ok(mut ctx) => {
                // A provider sends people back to the server's public
                // address, which is never taken from a request: without a
                // sound one, a server whose provider sign-in can run does
                // not start.
                let public_url = std::env::var(corvid_runtime::sign_in::public_address::PUBLIC_URL_ENV).ok();
                if let Some(reason) = corvid_runtime::sign_in::public_address::refusal(!ctx.providers.is_empty(), listen, public_url.as_deref()) {
                    eprintln!("error: {reason}");
                    return Ok(1);
                }
                // Over plain HTTP on this computer a cookie marked `Secure`
                // is one Safari never returns; the mark is left off there
                // and nowhere else, and the server says so as it starts.
                cookie_left_unmarked = crate::serve_auth::plain_http_here::leave_the_cookie_unmarked_here(&mut ctx, listen, public_url.as_deref());
                Some(Arc::new(ctx))
            }
            Err(err) => {
                eprintln!(
                    "error: {} declares an `identity` block whose login surface cannot be served: {err}",
                    file.display()
                );
                if err.starts_with("missing OAuth client") {
                    eprintln!("       or, to try the app on this computer without a provider, run `corvid serve --dev-sign-in`");
                }
                return Ok(1);
            }
        },
        None => None,
    };
    let dev_sign_in_served = auth_context.as_ref().is_some_and(|ctx| ctx.dev_sign_in.is_some());
    // Where the page's users outlive this server, as its page says it
    // (`DevSignIn::kept_after_stop`).
    let dev_sign_in_store = auth_context.as_ref().and_then(|ctx| ctx.dev_sign_in.as_ref()?.kept_after_stop().map(std::path::Path::to_path_buf));

    let addr: SocketAddr = listen
        .parse()
        .with_context(|| format!("invalid --listen address `{listen}` (expected host:port)"))?;

    // `corvid serve` has no interactive approver; instead every
    // `approve` boundary creates a pending entry in the in-memory
    // approval queue via `QueueApprover` and surfaces the queued
    // state as `RuntimeError::ApprovalQueued`. `finish` then answers
    // 202 + approval id. See `corvid_runtime::queue_approver` for the rationale.
    // Slice 52f: durable when a data dir is configured, in-memory
    // otherwise. A persisted queue survives a restart, so a dangerous
    // action queued for approval is not lost when the server bounces.
    let approval_queue = Arc::new(match &data_dir {
        Some(dir) => ApprovalQueueRuntime::open(approval_store_in(dir))
            .context("open durable approval queue for `corvid serve`")?,
        None => ApprovalQueueRuntime::open_in_memory()
            .context("open in-memory approval queue for `corvid serve`")?,
    });
    // Agent activity AA-1: one record per action call, durable beside the
    // approval queue, so a person's history survives a restart.
    // Retried action calls answer once (RA-1): kept beside the activity
    // history, for the time the source declares.
    let answered_calls = match ir.servers.iter().find_map(|server| server.retries_answered_ms) {
        Some(kept_ms) => {
            let path = data_dir.as_ref().map(|dir| dir.join("answered_calls.sqlite"));
            match corvid_runtime::answered_calls::AnsweredCalls::open(path.as_deref(), kept_ms) {
                Ok(calls) => {
                    // Answers kept past the declared time go when serve starts.
                    if let Err(problem) = calls.sweep(corvid_runtime::tracing::now_ms()) {
                        eprintln!("corvid serve: old answers for retried calls could not be removed: {problem}");
                    }
                    Some(Arc::new(calls))
                }
                Err(problem) => {
                    eprintln!("error: {} cannot keep answers for retried calls: {problem}", file.display());
                    return Ok(1);
                }
            }
        }
        None => None,
    };
    // This start of the server holds the calls it runs, so a later start
    // can tell a call still running from one that was never answered.
    let server_start = corvid_runtime::unanswered_calls::ServerStart::begin(data_dir.as_deref())
        .map_err(|why| anyhow::anyhow!("cannot mark this start of `corvid serve` as running: {why}"))?;
    let activity = Arc::new(
        match &data_dir {
            Some(dir) => corvid_runtime::activity::ActivityStore::open(dir.join("activity.sqlite"))
                .context("open the durable activity store for `corvid serve`")?,
            None => corvid_runtime::activity::ActivityStore::in_memory()
                .context("open the in-memory activity store for `corvid serve`")?,
        }
        .held_by(server_start.id()),
    );
    // Tool registry composition (slices 33Q1a + 33Q1b):
    //
    // - `tools.py` autoloader (33Q1b) runs FIRST. If a `tools.py`
    //   sits next to the source (or in the project root), embed
    //   Python via PyO3, import it, and materialise one Rust handler
    //   per `@tool("<name>")`-decorated implementation.
    // - `--with-tools-cdylib <path>` loader (33Q1a) runs SECOND. The
    //   cdylib's `__corvid_tool_<name>` symbols are dlsym'd,
    //   registered via `corvid_register_tool`, and bridged into the
    //   ToolRegistry through `dispatch_host_tool`.
    // - `extend` overwrites same-named entries, so cdylib (the
    //   explicit operator flag) wins precedence over tools.py
    //   (implicit autoload). Mental model: explicit beats implicit.
    //
    // Without either source, `host_tools` stays empty and the
    // interpreter's existing `UnknownTool` error surfaces the gap
    // at call time — the same behaviour the trial documented as
    // P1.1, now an honest signal rather than a silent regression.
    let host_tools = crate::host_tools::host_tools(file, &ir, tools_cdylib, "corvid serve")?;

    // What the project's `corvid.toml` says the program may reach (the
    // model catalog, file root, HTTP allowlist, embedder and MCP servers),
    // read by the one step `corvid run` and `corvid test` read it with.
    let mut builder = match corvid_driver::apply_project_config(Runtime::builder(), file) {
        Ok(builder) => builder,
        Err(problem) => {
            eprintln!("error: {} cannot start: {problem}", file.display());
            return Ok(1);
        }
    };
    // Sign-in keeps provider tokens in the auth context's store; the
    // runtime reads the same store for `by.token(...)`.
    if let Some(ctx) = &auth_context {
        builder = builder.caller_tokens(ctx.caller_tokens.clone());
    }
    // The project's declared choice (`[models] answers`, or the
    // `CORVID_ANSWERS` override), read as `corvid run` reads it.
    let answers = corvid_driver::load_recorded_answers(file).map_err(anyhow::Error::msg)?;
    let answers_dir = match answers {
        Some(_) => Some(corvid_driver::answers_dir_for(file).map_err(anyhow::Error::msg)?),
        None => None,
    };
    let runtime = corvid_driver::apply_model_wiring(
        builder
            // The process-wide runtime has no requester identity. Every
            // authenticated HTTP request installs its own contextual
            // QueueApprover below; any accidental non-request path fails
            // closed rather than minting an anonymous approval.
            .approver(Arc::new(ProgrammaticApprover::always_no()))
            // A request's caller is at a page or a client, not at the
            // server's terminal, so an `ask` or a `choose` is refused by
            // name, in a request and in a durable run alike, and never
            // waits on the terminal.
            .human_interactor(Arc::new(corvid_runtime::human::NoOneToAsk::ServedRequest))
            .tool_registry(host_tools.clone())
            // A served route that calls a connector operation must be able
            // to EXECUTE it. Without these two, the contract could
            // advertise a connector a route can never reach — the gap the
            // 52h audit found. The selected mode is validated below before
            // the server binds.
            .connector_mode(connector_mode)
            .connector_calls(corvid_runtime::connectors::connector_calls_from_ir(&ir))
            .python_calls(corvid_runtime::python_calls::python_calls_from_ir(&ir)),
        answers,
        &switches,
    )
    .build();
    if let Some(error) = runtime.model_catalog_error() {
        eprintln!("error: {error}");
        return Ok(1);
    }
    // A program that calls Python refuses to start, naming what is
    // missing, instead of failing its first request that calls Python.
    // `corvid run` and a built server run the same check.
    if let Err(problem) = runtime.check_python_at_start() {
        eprintln!("error: {} cannot start: {problem}", file.display());
        return Ok(1);
    }

    // Encryption at rest (K3): every data key the program's databases
    // declare, in its own module or an imported one, is read now, so a
    // missing key, or one that is not 32 bytes, refuses to start instead
    // of failing the first request that touches a `Secret` column. The
    // keys come from the program's one requirements list (B43 SH-1a).
    let requirements = match corvid_driver::program_requirements(&source, file) {
        Ok(requirements) => requirements,
        Err(diags) => {
            eprint!("{}", render_all_pretty(&diags, file, &source));
            return Ok(1);
        }
    };
    for variable in requirements.needed_at_start() {
        let checked = match &variable.reader {
            corvid_driver::VariableReader::DatabaseEncryption { database } => runtime.data_key(database, &variable.name).map(drop),
            corvid_driver::VariableReader::IdentityEncryption { identity } => {
                runtime.identity_keyring(identity, &variable.name, None).map(drop)
            }
            _ => continue,
        };
        if let Err(problem) = checked {
            eprintln!("error: {} cannot start: {problem}", file.display());
            return Ok(1);
        }
    }
    // Kept provider tokens survive a restart in the data directory,
    // sealed under the identity's declared key (user credentials C3a).
    if let (Some(ctx), Some(dir), Some(encryption)) =
        (&auth_context, &data_dir, identity_encryption.as_ref())
    {
        let opened = runtime
            .identity_keyring(&encryption.0, &encryption.1.secret, encryption.1.previous.as_deref())
            .map_err(corvid_runtime::RuntimeError::Other)
            .and_then(|keyring| corvid_runtime::caller_tokens::KeptTokenStore::open(dir.join("kept_tokens.sqlite"), keyring));
        match opened {
            Ok(store) => ctx.caller_tokens.attach_store(store),
            Err(problem) => {
                eprintln!("error: {} cannot keep provider tokens: {problem}", file.display());
                return Ok(1);
            }
        }
    }
    // An expired token of a provider declared `refreshed` is renewed at the
    // provider's token endpoint when it is read (user credentials C3b).
    if let Some(ctx) = &auth_context {
        if !ctx.refreshed_providers.is_empty() {
            ctx.caller_tokens.set_renewer(crate::serve_auth::token_renewer(ctx));
        }
    }

    // Connector startup closure, the same one `corvid run` enforces: a
    // program that declares connectors must have a real, executable mode
    // selected for every operation, or it refuses to start. Refusing here
    // (before binding) rather than at first request is what keeps
    // Contract Closure honest for connector-using routes.
    if !ir.connectors.is_empty() {
        let secret_present = |name: &str| runtime.secret_present(name);
        let egress_refusal = |url: &str| runtime.egress_refusal(url);
        let ctx = corvid_driver::ConnectorRuntimeContext {
            selected_mode: runtime.connector_mode(),
            egress_configured: runtime.egress_configured(),
            egress_refusal: &egress_refusal,
            replay_source_present: runtime.has_replay_source(),
            secret_present: &secret_present,
            executable_modes: &[
                corvid_ast::ConnectorMode::Mock,
                corvid_ast::ConnectorMode::Replay,
                corvid_ast::ConnectorMode::Real,
            ],
        };
        let refusals = corvid_driver::check_connector_startup(&ir, &ctx);
        if !refusals.is_empty() {
            for refusal in &refusals {
                eprintln!("{}", refusal.message());
            }
            return Ok(1);
        }
        // The resolved mode is deployment evidence, exactly as `corvid
        // run` records it.
        if let Some(selected) = runtime.connector_mode() {
            runtime.emit_host_event(
                "connector.mode_selected",
                serde_json::json!({
                    "mode": selected.as_str(),
                    "connectors": ir.connectors.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                }),
            );
        }
    }
    // Build the Application Contract + OpenAPI so the live backend
    // exposes its own machine-readable surface (slice 51r). Contract
    // generation is part of startup closure: a backend must never bind
    // while advertising an empty or stale machine-readable contract.
    // The source already compiled to IR, so a failure here is an internal
    // pipeline disagreement and is deliberately fatal.
    // Made once, here, so every answer carries the same time: when this
    // contract was made from the source (`SOURCE_DATE_EPOCH` when set).
    let generated_at = corvid_driver::contract_generated_at().map_err(|refused| anyhow::anyhow!("{refused}"))?;
    // The contract's cost bounds are priced as this runtime charges a call
    // (`Runtime::price_contract`), as a built server prices its own.
    let price_as_served = |pricing: &mut corvid_abi::contract_cost::ContractPricing| runtime.price_contract(pricing);
    let contract = corvid_driver::compile_to_application_contract_priced(
        &source,
        &file.display().to_string(),
        &generated_at,
        config.as_ref(),
        &price_as_served,
    )
    .map_err(|diags| {
        anyhow::anyhow!(
            "Application Contract generation failed after successful runtime compilation:\n{}",
            render_all_pretty(&diags, file, &source)
        )
    })?;
    // Durable action runs DR-1: an action that can reach a `with batch`
    // prompt runs as a durable job, so the server needs somewhere durable
    // to keep it and a declared retention for its result, and the action
    // needs a signed-in person to run as. Any of them missing refuses to
    // start, by name, never a fallback to memory that loses a paid batch.
    let durable_actions: Vec<String> = contract.durable_action_names();
    let durable_settings = match durable_run_settings(&durable_actions, &contract, &ir, data_dir.is_some()) {
        Ok(settings) => settings,
        Err(problem) => {
            eprintln!("error: {} {problem}", file.display());
            return Ok(1);
        }
    };
    let durable_runs = match (durable_settings, &data_dir) {
        (Some(settings), Some(dir)) => match durable_runs::DurableRuns::open(&dir.join("durable_runs"), settings.kept_ms, settings.at_once, &settings.per_action) {
            Ok(runs) => Some(Arc::new(runs)),
            Err(problem) => {
                eprintln!("error: {} has durable actions, but their runs cannot be kept: {problem}", file.display());
                return Ok(1);
            }
        },
        _ => None,
    };
    // A call left `pending` by a server that has ended was never answered:
    // it is recorded as stopped now, before this server takes a request. A
    // durable run's record is the queue's, which runs it again, so it is
    // handed there first, also when an earlier release admitted it.
    if let Some(runs) = &durable_runs {
        for id in runs.unended_activities() {
            if let Err(problem) = activity.hand_to_queue(&id) {
                eprintln!("corvid serve: the activity store failed: {problem}");
            }
        }
    }
    match corvid_runtime::unanswered_calls::end_calls_of_ended_starts(&activity, data_dir.as_deref(), epoch_ms()) {
        Ok(ended) => {
            if let Some(said) = corvid_runtime::unanswered_calls::said_at_start(ended) {
                eprintln!("corvid serve: {said}");
            }
        }
        Err(problem) => eprintln!("corvid serve: the activity store failed: {problem}"),
    }
    let contract_json =
        serde_json::to_string(&contract).context("serialize live Corvid Application Contract")?;
    let openapi_json = serde_json::to_string(&corvid_abi::openapi::emit_openapi(&contract))
        .context("serialize live Corvid OpenAPI contract")?;

    // The project's own compiled event scripts, chosen by the rule a
    // built server follows too (`corvid_driver::project_event_scripts`).
    let project_events = corvid_driver::project_event_scripts::project_event_scripts(file, |path| {
        ir.servers.iter().flat_map(http_routes).any(|route| route.path == path && route.method == HttpMethod::Get)
    })?;
    let mut page_scripts = browser_asset::PageScripts::default();
    let mut compiled_assets: Vec<_> = corvid_driver::live_script::for_contract(&contract.live)?
        .into_iter()
        .map(|(name, mime, bytes)| (name, mime, match bytes {
            std::borrow::Cow::Borrowed(bytes) => Bytes::from_static(bytes),
            std::borrow::Cow::Owned(bytes) => Bytes::from(bytes),
        }))
        .collect();
    // Corvid's look, for every page that brings none of its own.
    compiled_assets.push((
        browser_asset::LOOK_NAME,
        "text/css; charset=utf-8",
        Bytes::from_static(browser_asset::LOOK_CSS.as_bytes()),
    ));
    // The app's icon, which every page links unless it names its own.
    compiled_assets.push((
        corvid_runtime::page_icon::ICON_NAME,
        corvid_runtime::page_icon::ICON_TYPE,
        Bytes::from_static(corvid_runtime::page_icon::ICON_SVG.as_bytes()),
    ));
    {
        let mime = "text/javascript; charset=utf-8";
        // The script that sends a page's forms: the same bytes a built
        // server sends (`corvid_driver::forms_script`).
        use corvid_runtime::page_forms::FORMS_SCRIPT_NAME;
        let forms = Bytes::from(corvid_driver::forms_script::forms_script_for(&contract));
        page_scripts.action_forms = Some(browser_asset::PageScripts::tag(FORMS_SCRIPT_NAME, &forms));
        compiled_assets.push((FORMS_SCRIPT_NAME, mime, forms));
        // The fixed scripts a page loads: the same list, and the same
        // bytes, a built server sends (`corvid_runtime::page_scripts`).
        for script in corvid_runtime::page_scripts::served_by(|path| {
            ir.servers.iter().flat_map(http_routes).any(|route| route.method == HttpMethod::Get && route.path == path)
        }) {
            compiled_assets.push((script.name, mime, Bytes::from_static(script.body.as_bytes())));
        }
        // The modules the forms script imports, the same bytes a built
        // server sends (`corvid_runtime::page_forms`).
        for &(name, module) in corvid_runtime::page_forms::FORMS_SCRIPT_IMPORTS {
            compiled_assets.push((name, mime, Bytes::from_static(module.as_bytes())));
        }
    }
    if let Some(events) = project_events {
        for script in events.scripts {
            let bytes = Bytes::from(script.bytes);
            match script.name {
                "events.js" => page_scripts.events = Some(browser_asset::PageScripts::tag(script.name, &bytes)),
                "events.quantity.js" => page_scripts.quantity = Some(browser_asset::PageScripts::tag(script.name, &bytes)),
                _ => {}
            }
            compiled_assets.push((script.name, script.mime, bytes));
        }
    } else if !ir.servers.iter().flat_map(http_routes)
        .any(|r| r.path == "/target/wasm/events.js" && r.method == HttpMethod::Get) {
        let bytes = Bytes::from_static(corvid_driver::FORM_CONTROLS_JS.as_bytes());
        let mime = "text/javascript; charset=utf-8";
        page_scripts.events = Some(browser_asset::PageScripts::tag("events.js", &bytes));
        compiled_assets.push(("events.js", mime, bytes));
    }
    // Large uploads held on disk (U2): opened only when the source asks,
    // and a directory that cannot be made private refuses to start,
    // never a silent fallback to memory.
    let holds_uploads = ir.servers.iter().flat_map(|server| &server.routes).any(|route| {
        route.upload_policy.as_ref().is_some_and(|policy| policy.disk_over_bytes.is_some())
    });
    let held_uploads = if holds_uploads {
        let base = corvid_runtime::held_upload::UploadDir::base(data_dir.as_deref());
        match base.and_then(|base| corvid_runtime::held_upload::UploadDir::open(&base)) {
            Ok(dir) => Some(Arc::new(dir)),
            Err(problem) => {
                eprintln!("error: {} holds large uploads on disk (`disk_over_mb`), but {problem}", file.display());
                return Ok(1);
            }
        }
    } else {
        None
    };
    // Lineage L3b: a program that records its requests says where and
    // for how long; a location that cannot be made refuses to start.
    let request_traces = match request_traces::RequestTraces::from_source(&source, file) {
        Ok(traces) => traces.map(Arc::new),
        Err(problem) => {
            eprintln!("error: {} records its requests (`traces:`), but {problem}", file.display());
            return Ok(1);
        }
    };
    if let Some(traces) = &request_traces {
        traces.clone().spawn_sweeper();
    }
    // A request held for approval is stored beside the approval queue, so an
    // approval decided after a restart still runs what it approved (durable
    // held requests HR-1). An approval-gated entry point whose request could
    // not be stored faithfully refuses to start instead.
    let holds_requests = approval_gated(&ir);
    let held_requests = match data_dir.as_deref() {
        Some(dir) => {
            let refusals = held_requests::unholdable_entry_points(&ir);
            if !refusals.is_empty() {
                for refusal in &refusals {
                    eprintln!("error: {refusal}");
                }
                return Ok(1);
            }
            match held_requests::HeldRequests::open(dir) {
                Ok(store) => Arc::new(store),
                Err(error) => {
                    eprintln!("error: could not open the held-request store: {error}");
                    return Ok(1);
                }
            }
        }
        None => Arc::new(held_requests::HeldRequests::in_memory()),
    };
    // Results are kept where held requests are: on disk when there is a
    // data directory, so both survive a restart or neither does.
    let approved_results = match data_dir.as_deref() {
        Some(dir) => match approved_results::ApprovedResults::open(dir) {
            Ok(store) => Arc::new(store),
            Err(error) => {
                eprintln!("error: could not open the approved-result store: {error}");
                return Ok(1);
            }
        },
        None => Arc::new(approved_results::ApprovedResults::in_memory()),
    };
    let state = Arc::new(ServeState {
        held_uploads,
        request_traces,
        action_catalog: actions::catalog_marking_durable(&ir, &|name| durable_actions.iter().any(|durable| durable == name))?,
        live_routes: live::Routes::new(&ir)?,
        live_queries: Arc::default(),
        live_shutdown: tokio::sync::watch::channel(false).0,
        page_scripts,
        declared_types: Arc::new(ir.types.clone()),
        ir: Arc::new(ir),
        runtime,
        approval_queue,
        held_requests,
        approved_results,
        decision_claims: Arc::default(),
        decider: match &data_dir {
            Some(dir) => corvid_runtime::approval_decider::ApprovalDecider::open(dir),
            None => corvid_runtime::approval_decider::ApprovalDecider::alone(),
        }
        .map(Arc::new)
        .map_err(|why| anyhow::anyhow!("cannot name this server for approval decisions: {why}"))?,
        approvals_dir: data_dir.clone(),
        action_runs: Arc::default(),
        durable_runs: durable_runs.clone(),
        activity,
        server_start,
        answered_calls,
        contract_json,
        openapi_json,
        // Share the ONE AuthContext with the app-route enforcement path
        // (the login router below reuses the same Arc).
        auth_context: auth_context.clone(),
    });

    let mut app: Router<Arc<ServeState>> = Router::new()
        .route("/healthz", on(MethodFilter::GET, || async { StatusCode::OK }))
        // Ready means the stores a request needs answer: the approval
        // queue, and the sign-in store when the program has one. `/healthz`
        // says only that the process is up.
        .route(
            "/readyz",
            on(MethodFilter::GET, |State(state): State<Arc<ServeState>>| async move {
                let queue = state.approval_queue.check_readiness();
                let sign_in = state.auth_context.as_ref().map_or(Ok(()), |ctx| ctx.auth.check_readiness());
                match queue.and(sign_in) {
                    Ok(()) => StatusCode::OK.into_response(),
                    Err(error) => {
                        eprintln!("corvid serve: not ready: {error}");
                        (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({ "error": corvid_runtime::readiness::NOT_READY }))).into_response()
                    }
                }
            }),
        )
        // Admin endpoints (`E0-serve-5`). Read-only at the slice MVP
        // boundary; the transition surface (POST .../approve|deny) is
        // a follow-up. Hidden under `/__approvals` so they cannot
        // collide with an app-declared route.
        .route(
            "/__approvals",
            on(MethodFilter::GET, list_approvals),
        )
        .route(
            "/__approvals/:id",
            on(MethodFilter::GET, get_approval),
        )
        // Transition endpoints (`serve-6`): a reviewer marks an
        // approval granted, the server re-executes the original
        // request and returns the result; or marks it denied and
        // discards the pending invocation. axum 0.7 colon-capture.
        .route(
            "/__approvals/:id/approve",
            on(MethodFilter::POST, approve_approval),
        )
        .route(
            "/__approvals/:id/deny",
            on(MethodFilter::POST, deny_approval),
        )
        // The live backend advertises its own machine-readable surface
        // (slice 51r): the Application Contract at the well-known path
        // and a standard OpenAPI 3.1 document.
        // A run an action caller follows (live fan-out progress FP-2, FP-3):
        // its status, and its progress as Server-Sent Events.
        // A signed-in person's own action history (agent activity AA-1).
        .route("/__activity", on(MethodFilter::GET, activity_log::list))
        .route("/__activity/:id", on(MethodFilter::GET, activity_log::get))
        .route("/__activity/:id/undo", on(MethodFilter::POST, activity_log::undo))
        .route(action_runs::STATUS_ROUTE, on(MethodFilter::GET, action_runs::status))
        .route(action_runs::PROGRESS_ROUTE, on(MethodFilter::GET, action_runs::progress))
        .route(action_runs::CANCEL_ROUTE, on(MethodFilter::POST, action_runs::cancel))
        .route("/.well-known/corvid", on(MethodFilter::GET, serve_contract))
        .route(live::PATH, on(MethodFilter::GET, live::upgrade))
        // The script a page that streams loads: the same bytes for
        // everyone, so it is compressed and never private.
        .route(corvid_runtime::page_stream::SCRIPT_PATH, on(MethodFilter::GET, || async {
            let mut script = ([(axum::http::header::CONTENT_TYPE, corvid_runtime::page_stream::SCRIPT_TYPE)], corvid_runtime::page_stream::SCRIPT).into_response();
            script.extensions_mut().insert(answer_headers::FixedFile);
            script
        }))
        .route("/openapi.json", on(MethodFilter::GET, serve_openapi));

    if let Some(root) = corvid_runtime::web_assets::project_root(file) {
        for (name, mime) in corvid_runtime::web_assets::list(root)? {
            let route = format!("/assets/{name}");
            if state.ir.servers.iter().flat_map(http_routes).any(|r| r.path == route && r.method == HttpMethod::Get) {
                anyhow::bail!("GET {route} is already declared and cannot serve a public asset");
            }
            let bytes = Bytes::from(std::fs::read(root.join("assets").join(name))?);
            app = app.route(&route, browser_asset(bytes, mime, false));
        }
    }

    // A browser asks for `/favicon.ico` without reading a page; it is
    // answered the app's icon, unless the program answers it itself.
    let favicon = corvid_runtime::page_icon::FAVICON_PATH;
    if !state.ir.servers.iter().flat_map(http_routes).any(|r| r.path == favicon && r.method == HttpMethod::Get) {
        app = app.route(
            favicon,
            browser_asset(Bytes::from_static(corvid_runtime::page_icon::ICON_SVG.as_bytes()), corvid_runtime::page_icon::ICON_TYPE, false),
        );
    }

    for (name, mime, bytes) in compiled_assets {
        let route = format!("/target/wasm/{name}");
        if state.ir.servers.iter().flat_map(http_routes).any(|r| r.path == route && r.method == HttpMethod::Get) {
            anyhow::bail!("{}", corvid_driver::project_event_scripts::asset_route_taken(&route));
        }
        app = app.route(&route, browser_asset(bytes, mime, true));
    }

    // Slice 52a: register EVERY declared route and execute its body via
    // the synthetic per-route handler agent — any shape (path params,
    // query struct, typed body). No more `501 not_implemented` for
    // supported shapes. Routes sharing a path merge their methods.
    let mut by_path: std::collections::BTreeMap<String, axum::routing::MethodRouter<Arc<ServeState>>> =
        std::collections::BTreeMap::new();
    for server in &state.ir.servers {
        for route in http_routes(server) {
            let param_names: Vec<String> = state
                .ir
                .agents
                .iter()
                .find(|a| a.name == route.handler_agent)
                .map(|a| a.params.iter().map(|p| p.name.clone()).collect())
                .unwrap_or_default();
            if route.method == HttpMethod::Get && route.path == corvid_runtime::page_stream::SCRIPT_PATH {
                anyhow::bail!("route path `{}` is reserved for the browser streaming module", route.path);
            }
            if route.method == HttpMethod::Get && route.path == live::PATH {
                anyhow::bail!("route path `{}` is reserved for live subscriptions", route.path);
            }
            let meta = Arc::new(RouteMeta {
                form_encoded: route.form_encoded,
                response_kind: route.response_kind,
                handler_agent: route.handler_agent.clone(),
                path_params: route.path_params.clone(),
                query_ty: route.query_ty.clone(),
                body_ty: route.body_ty.clone(),
                upload_format: route.upload_format.clone(),
                upload_policy: route.upload_policy.as_ref().and_then(|policy| {
                    policy.max_bytes.map(|max_bytes| RouteUploadPolicy {
                        max_bytes,
                        accepted_mime: corvid_abi::app_contract::resolved_mime_for_upload(
                            route.upload_format.as_deref().unwrap_or(""),
                            &policy.mime,
                        ),
                        disk_over_bytes: policy.disk_over_bytes,
                    })
                }),
                param_names,
                method: route.method,
                route_path: route.path.clone(),
                policy: route.policy.clone(),
                approval_policy: route.approval_policy.clone(),
                // A verified route whose secret is missing or unusable
                // refuses to start rather than refusing every delivery.
                webhook: webhook::RouteWebhook::load(route, &state.runtime).map_err(anyhow::Error::msg)?,
                page_language: server.page_language.clone(),
            });
            let filter = method_filter(route.method);
            let mr = if route.upload_format.is_some() {
                on(
                    filter,
                    move |State(state): State<Arc<ServeState>>,
                          OriginalUri(uri): OriginalUri,
                          RawQuery(raw_query): RawQuery,
                          request: axum::extract::Request| {
                        let meta = meta.clone();
                        async move {
                            let (parts, body) = request.into_parts();
                            run_route(
                                state,
                                meta,
                                uri.path(),
                                raw_query.unwrap_or_default(),
                                parts.headers,
                                RouteRequestBody::StreamingUpload(body),
                            )
                            .await
                        }
                    },
                )
            } else {
                on(
                    filter,
                    move |State(state): State<Arc<ServeState>>,
                          OriginalUri(uri): OriginalUri,
                          RawQuery(raw_query): RawQuery,
                          headers: axum::http::HeaderMap,
                          body: Bytes| {
                        let meta = meta.clone();
                        async move {
                            run_route(
                                state,
                                meta,
                                uri.path(),
                                raw_query.unwrap_or_default(),
                                headers,
                                RouteRequestBody::Buffered(body),
                            )
                            .await
                        }
                    },
                )
            };
            let axum_path = corvid_route_to_axum_path(&route.path);
            match by_path.remove(&axum_path) {
                Some(existing) => {
                    by_path.insert(axum_path, existing.merge(mr));
                }
                None => {
                    by_path.insert(axum_path, mr);
                }
            }
        }
    }
    for (path, mr) in by_path {
        app = app.route(&path, mr);
    }
    // B10-2: one `POST /actions/<name>` per action. The checker refuses a
    // route declared at an action's path, so the two never collide.
    let action_catalog = &state.action_catalog;
    for (path, mr) in actions::endpoints(action_catalog) {
        app = app.route(&path, mr);
    }
    // B10-3b: the assistant endpoint and the person's confirmations, for
    // actions with an `assistants:` line.
    for (path, mr) in assistant_endpoint::routes(action_catalog, &contract) {
        app = app.route(&path, mr);
    }
    // B11-2b: a person's grants of authority to an assistant, served only
    // when the identity block declares `delegation: up_to`.
    let delegation_cap = state.auth_context.as_ref().and_then(|ctx| ctx.delegation_cap_secs);
    for (path, mr) in delegations::routes(action_catalog, delegation_cap) {
        app = app.route(&path, mr);
    }

    // Slice 52e: mount the login surface (`/auth/{provider}/login`,
    // `/callback`, `/logout`, `/session`) when an identity block is
    // declared. `with_state` finalises the auth router with its own
    // `AuthContext`, yielding a router compatible with the app's state so
    // it merges cleanly.
    let mounts_auth = auth_context.is_some();
    if let Some(auth_ctx) = auth_context {
        app = app.merge(crate::serve_auth::routes::auth_router().with_state(auth_ctx));
    }

    // Clone the Arc before `with_state` moves it so the startup
    // banner below can still see the IR for the 33Q9 approval-label
    // check.
    let state_for_banner = state.clone();
    // A path no route declares, or a method its route does not declare,
    // answers with the public failure envelope, in the words the built
    // server's wrapper uses (`build/server_render.rs`); the native route
    // parity test (`tests/native_routes.rs`) holds the two together.
    app = app
        .fallback(|| async { plain_answers::no_route_answers() })
        .method_not_allowed_fallback(|| async { no_route(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed", "method not allowed") });
    // A trailing or doubled slash reaches no route the program does not
    // declare with one, by the rule a built server follows too.
    let declared: Arc<Vec<String>> = Arc::new(state.ir.servers.iter().flat_map(|server| server.routes.iter().map(|route| route.path.clone())).collect());
    app = app.layer(axum::middleware::from_fn(move |request, next| empty_segments::refuse(declared.clone(), request, next)));
    // A person's browser is shown a failure as a page, on every route.
    app = app.layer(axum::middleware::from_fn_with_state(state.clone(), browser_form::failures_as_pages));
    // A body too large to read is taken before its `413` is sent, so the
    // client is not cut off while it still sends.
    app = app.layer(axum::middleware::from_fn(refused_body::take_before_refusing));
    // Whether a cache may keep an answer, and whether it is compressed:
    // the rule a built server follows too. Around everything above, so a
    // failure's page is decided as the answer it replaces would be.
    app = answer_headers::decided(app);
    // Every answer names its request, and the access log's line for it
    // carries the same id.
    app = app.layer(axum::middleware::from_fn(move |request, next| request_log::name_the_request(access_log, request, next)));
    let app = app.with_state(state);

    // HTTP workers evaluate the same nested Corvid calls as the CLI thread.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .thread_stack_size(crate::CLI_STACK_BYTES)
        .enable_all()
        .build()
        .context("build tokio runtime")?;
    rt.block_on(async move {
        // A table no migration created yet refuses the start, before
        // anything listens: never a failure on the first request.
        let stores_rows = corvid_driver::tables_at_start::refuse_missing_tables(
            "corvid serve", &state_for_banner.ir, &state_for_banner.runtime, &source, file,
        ).await?;
        live::share_commits(&state_for_banner.ir, &state_for_banner.runtime).await?;
        if state_for_banner.durable_runs.is_some() {
            durable_runs::spawn_worker(state_for_banner.clone());
        }
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("bind {addr}"))?;
        // The address bound, so `--listen 127.0.0.1:0` reports the port the
        // operating system chose.
        let bound = listener.local_addr().unwrap_or(addr);
        // Listen for a stop before saying the server is ready. Whoever reads
        // the line below may stop the server at once, and a signal that
        // arrives before its handler is registered ends the process without
        // draining.
        let stop = StopSignals::listen().context("listen for shutdown signal")?;
        println!("corvid serve: listening on http://{bound}");
        // The program is compiled once, at start; a reload does not pick up
        // an edit (first-hour audit, macOS stumble 13). Reloading on a source
        // change comes with `corvid dev` (52n).
        println!("  restart `corvid serve` to pick up edits to the source");
        // Where model answers come from, for a program that asks a model:
        // recorded answers, a model, or none set. A project that chose
        // recorded answers is told so whatever it declares.
        let asks_a_model = !state_for_banner.ir.prompts.is_empty() || answers_dir.is_some();
        if let Some(line) = corvid_runtime::model_answers_line::model_answers_line(asks_a_model, answers_dir.as_deref(), state_for_banner.runtime.default_model()) {
            println!("{line}");
        }
        println!("{}", corvid_runtime::kept_state_line::kept_state_line(data_dir.as_deref(), stores_rows));
        // An app whose requests can wait for approval loses them on restart
        // without a data directory, so say so where an operator looks
        // (durable held requests HR-2).
        if data_dir.is_none() && holds_requests {
            eprintln!(
                "warning: this app's requests can wait for approval, but without CORVID_SERVE_DATA_DIR a restart loses every pending approval and the request it holds"
            );
        }
        // Slice 52a: every declared route is served — its body executes
        // through the synthetic per-route handler agent. The
        // approval-gated label (33Q9) is a recursive IR walk of the
        // handler body for a reachable `IrStmt::Approve` (a conservative
        // under-count — no false positives).
        // What can wait for a person's approval is marked, a route or an
        // action alike, in words an operator reads.
        const WAITS: &str = "  (can wait for approval: answers 202 while it waits)";
        for server in &state_for_banner.ir.servers {
            for route in http_routes(server) {
                let approves =
                    agent_body_contains_approve(&state_for_banner.ir, &route.handler_agent);
                let tag = if approves { WAITS } else { "" };
                println!("  {:<6} {}{tag}", route.method.as_str(), route.path);
            }
        }
        for action in &state_for_banner.ir.actions {
            // The checker requires an action that can reach an `approve`
            // to say who decides it.
            let tag = if action.approval.is_some() { WAITS } else { "" };
            println!("  POST   {}{}{tag}", corvid_types::action_input::ACTIONS_PATH, action.name);
        }
        if state_for_banner.ir.actions.iter().any(|action| action.assistants.is_some()) {
            println!("  POST   {:<28} -> assistant tools (MCP); each call waits for its person", assistant_endpoint::MCP_PATH);
            println!("  POST   /__confirmations/<id>/confirm|decline -> the person decides their assistant's call");
        }
        // The approval addresses only for a program whose requests can
        // wait for one: listed for every program, they told a reader of a
        // program with no approvals that it had some.
        if holds_requests {
            println!("  GET    /__approvals                -> pending approvals: a page for approvers, JSON for programs");
            println!("  GET    /__approvals/<id>           -> fetch one pending approval");
            println!("  POST   /__approvals/<id>/approve   -> approve + re-execute the original request");
            println!("  POST   /__approvals/<id>/deny      -> deny + drop the pending invocation");
        }
        println!("  GET    /.well-known/corvid         -> the Application Contract");
        println!("  GET    /openapi.json               -> OpenAPI 3.1");
        if mounts_auth {
            println!("  GET    /auth/<provider>/login      -> begin OAuth login (PKCE + state + nonce)");
            println!("  GET    /auth/<provider>/callback   -> complete login, issue a session cookie");
            println!("  POST   /auth/logout                -> revoke the session + clear the cookie");
            println!("  GET    /auth/session               -> the current authenticated actor");
        }
        if cookie_left_unmarked {
            println!("corvid serve: {}", crate::serve_auth::plain_http_here::NOTE);
        }
        if dev_sign_in_served {
            println!("  GET    /auth/dev                   -> development sign-in page");
            println!("corvid serve: {}", corvid_runtime::sign_in::dev::warning(&bound.to_string(), dev_sign_in_store.as_deref()));
        }
        let (shutdown, requested) = tokio::sync::oneshot::channel();
        let server = std::future::IntoFuture::into_future(
            axum::serve(listener, app).with_graceful_shutdown(async { let _ = requested.await; })
        );
        tokio::pin!(server);
        tokio::select! {
            outcome = &mut server => return outcome.context("serve"),
            () = stop.wait() => {}
        }
        state_for_banner.live_shutdown.send_replace(true);
        let _ = shutdown.send(());
        eprintln!("corvid serve: {}", corvid_runtime::server_stop::DRAINING);
        let drain = async {
            let result = server.await;
            state_for_banner.live_shutdown.closed().await;
            // Runs answered before the stop are still sent to the declared
            // collector (lineage L4).
            if let Some(traces) = &state_for_banner.request_traces {
                traces.drain_exports().await;
            }
            result
        };
        let drained = match tokio::time::timeout(std::time::Duration::from_secs(corvid_runtime::server_stop::DRAIN_SECONDS), drain).await {
            Ok(outcome) => outcome.context("drain server"),
            Err(_) => {
                eprintln!("corvid serve: {}", corvid_runtime::server_stop::deadline_passed());
                Ok(())
            }
        };
        // Whatever is still running is cut off when this returns: a request
        // past the deadline, or a run no connection was waiting on. Each is
        // recorded as stopped now, so nothing is left `pending` for the
        // next start to tidy.
        match corvid_runtime::unanswered_calls::end_calls_of(&state_for_banner.activity, &state_for_banner.server_start, epoch_ms()) {
            Ok(ended) => {
                if let Some(said) = corvid_runtime::unanswered_calls::said_at_stop(ended) {
                    eprintln!("corvid serve: {said}");
                }
            }
            Err(problem) => eprintln!("corvid serve: the activity store failed: {problem}"),
        }
        drained
    })?;
    Ok(0)
}

/// The signals that stop the server: an interactive interruption and the
/// termination signal a service manager sends. They are registered when
/// this is made, not when it is first waited on, so a stop sent the moment
/// the server says it is listening is heard.
struct StopSignals {
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
    #[cfg(windows)]
    interrupt: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    ctrl_break: tokio::signal::windows::CtrlBreak,
}

impl StopSignals {
    /// Register for the signals now.
    fn listen() -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            Ok(Self { interrupt: signal(SignalKind::interrupt())?, terminate: signal(SignalKind::terminate())? })
        }
        #[cfg(windows)]
        {
            Ok(Self { interrupt: tokio::signal::windows::ctrl_c()?, ctrl_break: tokio::signal::windows::ctrl_break()? })
        }
        #[cfg(not(any(unix, windows)))]
        {
            Ok(Self {})
        }
    }

    /// Wait for the first of them.
    async fn wait(mut self) {
        #[cfg(unix)]
        tokio::select! {
            _ = self.interrupt.recv() => {}
            _ = self.terminate.recv() => {}
        }
        #[cfg(windows)]
        tokio::select! {
            _ = self.interrupt.recv() => {}
            _ = self.ctrl_break.recv() => {}
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = &mut self;
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

/// The approval queue `corvid serve` keeps in its data directory.
/// `corvid approvals` opens this same file when no other is named.
pub(crate) fn approval_store_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    corvid_runtime::approval_queue::approval_store_in(data_dir)
}

/// Create and return the directory named by `CORVID_SERVE_DATA_DIR`.
/// An unset or empty value keeps the server's data in memory.
pub(crate) fn serve_data_dir() -> Result<Option<std::path::PathBuf>, String> {
    corvid_runtime::data_dir::from_environment()
}


/// The declared `identity` block, read from the source as every server
/// reads it (`corvid_driver::declared_identity`).
pub(crate) fn declared_identity(source: &str) -> Option<corvid_ast::IdentityDecl> {
    corvid_driver::declared_identity(source)
}

/// Milliseconds since the Unix epoch (slice 52f).
fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Serve the Application Contract JSON (slice 51r).
async fn serve_contract(State(state): State<Arc<ServeState>>) -> Response {
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        state.contract_json.clone(),
    )
        .into_response()
}

/// Serve the OpenAPI 3.1 JSON (slice 51r).
async fn serve_openapi(State(state): State<Arc<ServeState>>) -> Response {
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        state.openapi_json.clone(),
    )
        .into_response()
}


#[cfg(test)]
mod tests {
    use crate::request_text::{coerce_str_to_value, urlencoded_record};
    use corvid_text::decode_form_component as urldecode;
    use corvid_driver::Value;
    use corvid_resolve::DefId;
    use corvid_types::Type;
    use std::collections::HashMap;
    use corvid_ast::Span;
    use corvid_ir::{IrField, IrType};

    #[test]
    fn coerce_parses_scalar_types() {
        let types = HashMap::new();
        assert!(matches!(coerce_str_to_value("42", &Type::Int, &types), Ok(Value::Int(42))));
        assert!(matches!(
            coerce_str_to_value("3.5", &Type::Float, &types),
            Ok(Value::Float(f)) if (f - 3.5).abs() < 1e-9
        ));
        assert!(matches!(
            coerce_str_to_value("true", &Type::Bool, &types),
            Ok(Value::Bool(true))
        ));
        assert!(matches!(
            coerce_str_to_value("hello", &Type::String, &types),
            Ok(Value::String(s)) if &*s == "hello"
        ));
        assert!(matches!(
            coerce_str_to_value("19.90", &Type::Decimal, &types),
            Ok(Value::Decimal(d)) if d.to_string() == "19.90"
        ));
    }

    #[test]
    fn coerce_rejects_malformed_values_and_types_text_cannot_hold() {
        let types = HashMap::new();
        use corvid_public_json::refused_input::{Kind, Why};
        // Each says why, as the kind of value its type holds.
        assert_eq!(coerce_str_to_value("notanint", &Type::Int, &types).unwrap_err(), Why::NotA(Kind::WholeNumber));
        assert_eq!(coerce_str_to_value("19.9.0", &Type::Decimal, &types).unwrap_err(), Why::NotA(Kind::Amount));
        // Was passed on as a String where a list was declared.
        assert_eq!(coerce_str_to_value("1,2", &Type::List(Box::new(Type::Int)), &types).unwrap_err(), Why::NotAccepted);
    }

    #[test]
    fn urldecode_handles_percent_and_plus() {
        assert_eq!(urldecode("a%20b+c").unwrap(), "a b c");
        assert_eq!(urldecode("plain").unwrap(), "plain");
    }

    #[test]
    fn query_string_coerces_struct_fields() {
        let ty = IrType {
            id: DefId(9),
            name: "Filter".into(),
            fields: vec![
                IrField {
                    name: "limit".into(),
                    ty: Type::Int,
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
                IrField {
                    name: "q".into(),
                    ty: Type::String,
                    refinement: None,
                    label: None,
                    json_key: None,
                    span: Span::new(0, 0),
                },
            ],
            variants: vec![],
            span: Span::new(0, 0),
        };
        let mut types_by_id: HashMap<DefId, &IrType> = HashMap::new();
        types_by_id.insert(DefId(9), &ty);
        let value =
            urlencoded_record("limit=10&q=widgets", &Type::Struct(DefId(9)), &types_by_id, corvid_public_json::refused_input::Sent::Query)
                .expect("coerces");
        let Value::Struct(s) = value else {
            panic!("expected struct")
        };
        assert!(matches!(s.get_field("limit"), Some(Value::Int(10))));
        assert!(matches!(s.get_field("q"), Some(Value::String(v)) if &*v == "widgets"));
    }

    #[test]
    fn query_string_reports_missing_field() {
        let ty = IrType {
            id: DefId(9),
            name: "Filter".into(),
            fields: vec![IrField {
                name: "limit".into(),
                ty: Type::Int,
                refinement: None,
                label: None,
                json_key: None,
                span: Span::new(0, 0),
            }],
            variants: vec![],
            span: Span::new(0, 0),
        };
        let mut types_by_id: HashMap<DefId, &IrType> = HashMap::new();
        types_by_id.insert(DefId(9), &ty);
        assert!(urlencoded_record("", &Type::Struct(DefId(9)), &types_by_id, corvid_public_json::refused_input::Sent::Query).is_err());
    }
}
