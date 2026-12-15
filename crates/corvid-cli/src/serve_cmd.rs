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
//! `crate::serve_approval`); existing approver impls (StdinApprover /
//! ProgrammaticApprover) never produce this variant and need no change.
//!
//! Routes that match neither shape (path params, query types) answer
//! `501` so the gap is explicit rather than a silent `404`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::{RawPathParams, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{on, MethodFilter};
use axum::{Json, Router};
use corvid_ast::{HttpMethod, RouteResponseKind};
use corvid_driver::{
    compile_to_ir_with_config_at_path,
    load_corvid_config_for, render_all_pretty,
    run_ir_with_runtime, InterpErrorKind, RunError, Runtime, RuntimeError, Value,
};
use corvid_ir::{IrFile, IrStmt, IrType};
use corvid_resolve::DefId;
use corvid_runtime::approval_authorization::ApprovalActorContext;
use corvid_runtime::approval_queue::ApprovalQueueRuntime;
use corvid_runtime::approvals::ProgrammaticApprover;
use corvid_types::Type;
use corvid_vm::{
    decode_public_json, encode_public_json, JsonDecodeError,
    UnknownFields,
};

use crate::request_text::{coerce_str_to_value, urlencoded_record};

mod answered_calls;
mod approval_reader;
mod approvals_page;
mod action_runs;
mod durable_runs;
mod granted_approval;
mod decision_claims;
pub(crate) mod held_requests;
mod approved_results;
mod moved_on;
mod activity_log;
mod actions;
mod assistant_endpoint;
mod browser_asset;
mod browser_form;
mod delegations;
mod live_assets;
mod live;
mod missing_tables;
mod own_origin;
mod public_failure;
mod request_traces;
mod route_stream;
mod webhook;
use browser_asset::browser_asset;
pub(crate) use browser_asset::with_look;
use public_failure::{log_failure, public_failure};

use crate::serve_approval::{ApprovalQueuePolicy, ApprovalRequester, QueueApprover};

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
struct ServeState {
    /// The private directory for uploads held on disk, opened at startup
    /// only when a route declares `@upload(..., disk_over_mb: N)`.
    held_uploads: Option<Arc<corvid_runtime::held_upload::UploadDir>>,
    /// Where each request is recorded as its own run (`traces:`, lineage
    /// L3b); `None` for `traces: none`.
    request_traces: Option<Arc<request_traces::RequestTraces>>,
    action_catalog: Vec<Arc<actions::ActionEndpoint>>,
    live_routes: live::Routes,
    /// One evaluation per distinct live query, shared by its subscribers.
    live_queries: Arc<live::SharedQueries>,
    live_shutdown: tokio::sync::watch::Sender<bool>,
    page_scripts: browser_asset::PageScripts,
    ir: Arc<IrFile>,
    /// The program's declarations, shared with streamed replies, which
    /// encode chunks after the request handler returns.
    declared_types: Arc<Vec<IrType>>,
    runtime: Runtime,
    approval_queue: Arc<ApprovalQueueRuntime>,
    /// Requests held for approval, by approval id, stored beside the
    /// approval queue (durable held requests HR-1) so the transition handler
    /// can re-run the agent on `/approve` without the client re-
    /// POSTing the original request. Populated by the dispatch
    /// handlers on the queued path; drained on either `/approve`
    /// (re-executed) or `/deny` (discarded).
    held_requests: Arc<held_requests::HeldRequests>,
    /// What each approved request returned, for the person who asked.
    approved_results: Arc<approved_results::ApprovedResults>,
    /// The approvals a reviewer's decision is being made on right now, so
    /// a held request runs for one decision only.
    decision_claims: Arc<decision_claims::DecisionClaims>,
    /// Action runs a caller follows with `Prefer: respond-async` (live
    /// fan-out progress FP-2), by run ID.
    action_runs: action_runs::Runs,
    /// The program's durable action runs and their queue (durable action
    /// runs DR-2), when it has a durable action.
    durable_runs: Option<Arc<durable_runs::DurableRuns>>,
    /// Every action call made for a signed-in person, with its confirmation,
    /// approval and execution kept apart (agent activity AA-1). Durable in
    /// the data directory.
    activity: Arc<corvid_runtime::activity::ActivityStore>,
    /// Kept answers for retried action calls (RA-1), opened only when a
    /// server declares `retries answered for:`.
    answered_calls: Option<Arc<answered_calls::AnsweredCalls>>,
    /// The Application Contract JSON, served at `/.well-known/corvid`
    /// so clients + tooling discover the surface from the live backend
    /// (slice 51r). `{}` when the contract could not be built.
    contract_json: String,
    /// The OpenAPI 3.1 JSON, served at `/openapi.json` (slice 51r).
    openapi_json: String,
    /// The shared auth configuration (slice 52f) — the SAME
    /// `AuthContext` the `/auth/...` login routes use, so app-route
    /// enforcement and the login surface resolve sessions against one
    /// store. `None` when the program declares no `identity` block.
    auth_context: Option<Arc<crate::serve_auth::context::AuthContext>>,
}

pub(crate) fn cmd_serve(
    file: &Path,
    listen: &str,
    tools_cdylib: Option<&Path>,
    mode: Option<&str>,
    access_log: bool,
    dev_sign_in: bool,
) -> Result<u8> {
    let connector_mode = crate::run_cmd::parse_connector_mode(mode)?;
    let source =
        std::fs::read_to_string(file).with_context(|| format!("read {}", file.display()))?;
    let config = load_corvid_config_for(file);
    let ir = match compile_to_ir_with_config_at_path(&source, file, config.as_ref()) {
        Ok(ir) => ir,
        Err(diags) => {
            eprint!("{}", render_all_pretty(&diags, file, &source));
            return Ok(1);
        }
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
    let auth_context = match identity {
        Some(identity) => match crate::serve_auth::context::AuthContext::from_identity(
            &identity,
            data_dir.as_deref(),
            dev_sign_in,
        ) {
            Ok(ctx) => Some(Arc::new(ctx)),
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

    let addr: SocketAddr = listen
        .parse()
        .with_context(|| format!("invalid --listen address `{listen}` (expected host:port)"))?;

    // `corvid serve` has no interactive approver; instead every
    // `approve` boundary creates a pending entry in the in-memory
    // approval queue via `QueueApprover` and surfaces the queued
    // state as `RuntimeError::ApprovalQueued`. `finish` then answers
    // 202 + approval id. See `crate::serve_approval` for the rationale.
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
            match answered_calls::AnsweredCalls::open(path.as_deref(), kept_ms) {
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
    let activity = Arc::new(match &data_dir {
        Some(dir) => corvid_runtime::activity::ActivityStore::open(dir.join("activity.sqlite"))
            .context("open the durable activity store for `corvid serve`")?,
        None => corvid_runtime::activity::ActivityStore::in_memory()
            .context("open the in-memory activity store for `corvid serve`")?,
    });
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

    let http_policy = corvid_driver::load_http_egress_policy(file);
    let io_policy = corvid_driver::load_io_tool_policy(file);
    let rag_embedder = match corvid_driver::load_rag_embedder(file) {
        Ok(embedder) => embedder,
        Err(problem) => {
            eprintln!("error: {} cannot start: {problem}", file.display());
            return Ok(1);
        }
    };
    let mut builder = Runtime::builder();
    // The model catalog is the program's project's, wherever serve is
    // started from, as `corvid run` reads it (config location CL-1).
    if let Some(dir) = std::fs::canonicalize(file).ok().and_then(|source| source.parent().map(Path::to_path_buf)) {
        builder = builder.model_catalog_root(dir);
    }
    if let Some(embedder) = rag_embedder.clone() {
        builder = builder.rag_embedder(embedder);
    }
    // Sign-in keeps provider tokens in the auth context's store; the
    // runtime reads the same store for `by.token(...)`.
    if let Some(ctx) = &auth_context {
        builder = builder.caller_tokens(ctx.caller_tokens.clone());
    }
    // The project's declared choice (`[models] answers`, or the
    // `CORVID_ANSWERS` override), read as `corvid run` reads it.
    let answers = corvid_driver::load_recorded_answers(file).map_err(anyhow::Error::msg)?;
    let answers_dir = answers.is_some().then(|| corvid_driver::answers_dir_for(file));
    let runtime = corvid_driver::apply_model_wiring(
        builder
            .http_policy(http_policy.clone())
            .io_policy(io_policy.clone())
            // The process-wide runtime has no requester identity. Every
            // authenticated HTTP request installs its own contextual
            // QueueApprover below; any accidental non-request path fails
            // closed rather than minting an anonymous approval.
            .approver(Arc::new(ProgrammaticApprover::always_no()))
            .tool_registry(host_tools.clone())
            // A served route that calls a connector operation must be able
            // to EXECUTE it. Without these two, the contract could
            // advertise a connector a route can never reach — the gap the
            // 52h audit found. The selected mode is validated below before
            // the server binds.
            .connector_mode(connector_mode)
            .connector_calls(corvid_runtime::connectors::connector_calls_from_ir(&ir)),
        answers,
    )
    .build();
    if let Some(error) = runtime.model_catalog_error() {
        eprintln!("error: {error}");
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
    let generated_at =
        std::env::var("CORVID_BUILD_DATE").unwrap_or_else(|_| "unknown".to_string());
    // The contract's cost bounds are priced as this runtime charges a call:
    // its effective prices, the `corvid.toml` override included, and its
    // default model (model prices MP-4b).
    let price_as_served = |pricing: &mut corvid_abi::contract_cost::ContractPricing| {
        let default_model = runtime.default_model().to_string();
        if !default_model.is_empty() {
            pricing.set_default_model(&default_model, runtime.model_provider_name(&default_model).map(str::to_string));
        }
        for model in pricing.model_names() {
            if let Some(prices) = runtime.model_prices(&model) {
                let priced_by = if runtime.model_price_is_configured(&model) {
                    corvid_abi::contract_cost::PricedBy::Configured
                } else {
                    corvid_abi::contract_cost::PricedBy::Declared
                };
                let prices = corvid_abi::contract_cost::ModelPrices {
                    input_per_million: prices.input_per_million,
                    output_per_million: prices.output_per_million,
                    cache_read_per_million: prices.cache_read_per_million,
                    cache_write_per_million: prices.cache_write_per_million,
                    batch_per_million: prices.batch_per_million,
                };
                pricing.configure(&model, runtime.model_provider_name(&model).map(str::to_string), prices, priced_by);
            }
        }
    };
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
    let contract_json =
        serde_json::to_string(&contract).context("serialize live Corvid Application Contract")?;
    let openapi_json = serde_json::to_string(&corvid_abi::openapi::emit_openapi(&contract))
        .context("serialize live Corvid OpenAPI contract")?;

    let asset_dir = corvid_driver::wasm_output_dir_for(file);
    let quantity_page = asset_dir.join("events.js").is_file()
        && asset_dir.join("events.quantity.js").is_file()
        && !ir.servers.iter().flat_map(http_routes).any(|route|
            route.path == "/target/wasm/events.quantity.js" && route.method == HttpMethod::Get);
    let mut page_scripts = browser_asset::PageScripts::default();
    let mut compiled_assets = live_assets::for_contract(&contract.live)?;
    // Corvid's look, for every page that brings none of its own.
    compiled_assets.push((
        browser_asset::LOOK_NAME,
        "text/css; charset=utf-8",
        Bytes::from_static(browser_asset::LOOK_CSS.as_bytes()),
    ));
    {
        let mime = "text/javascript; charset=utf-8";
        let ordinary: Vec<_> = contract.actions.iter().filter(|action| !action.callable.capabilities.streaming)
            .map(|action| &action.callable.name).collect();
        let progress: Vec<_> = contract.actions.iter().filter_map(|action| {
            action.progress.as_ref().map(|capability| (&action.callable.name, capability))
        }).collect();
        let forms = Bytes::from(format!(
            "const liveFormActions = new Set({});\nconst progressCapabilities = new Map({});\n{}",
            serde_json::to_string(&ordinary)?,
            serde_json::to_string(&progress)?,
            include_str!("serve_cmd/action-forms.js")
        ));
        page_scripts.action_forms = Some(browser_asset::PageScripts::tag("action-forms.js", &forms));
        compiled_assets.push(("action-forms.js", mime, forms));
        compiled_assets.push(("action-progress.js", mime, Bytes::from_static(include_bytes!(
            "serve_cmd/action-progress.js"
        ))));
        if !ir.servers.iter().flat_map(http_routes).any(|route|
            route.method == HttpMethod::Get && route.path == "/target/wasm/project-board.js") {
            compiled_assets.push(("project-board.js", mime, Bytes::from_static(include_bytes!(
                "serve_cmd/project-board.js"
            ))));
        }
        // The person's activity panel, which `ui.activity_history` places
        // (agent activity AA-3).
        compiled_assets.push(("activity-history.js", mime, Bytes::from_static(include_bytes!(
            "serve_cmd/activity-history.js"
        ))));
        compiled_assets.push(("live-actions.js", mime, Bytes::from_static(include_bytes!(
            "../../../sdk/typescript/client/browser/live-actions.js"
        ))));
        compiled_assets.push(("csrf.js", mime, Bytes::from_static(include_bytes!(
            "../../../sdk/typescript/client/browser/csrf.js"
        ))));
    }
    if asset_dir.join("events.js").try_exists()? || asset_dir.join("events.wasm").try_exists()? {
        for (name, mime) in [
            ("events.js", "text/javascript; charset=utf-8"),
            ("events.wasm", "application/wasm"),
            ("events.quantity.js", "text/javascript; charset=utf-8"),
        ] {
            if name == "events.quantity.js" && !quantity_page {
                continue;
            }
            let path = asset_dir.join(name);
            let bytes = Bytes::from(std::fs::read(&path)
                .with_context(|| format!("read browser asset {}; rebuild src/events.cor", path.display()))?);
            match name {
                "events.js" => page_scripts.events = Some(browser_asset::PageScripts::tag(name, &bytes)),
                "events.quantity.js" => page_scripts.quantity = Some(browser_asset::PageScripts::tag(name, &bytes)),
                _ => {}
            }
            compiled_assets.push((name, mime, bytes));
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
        let base = match &data_dir {
            Some(dir) => Ok(dir.join("uploads")),
            None => corvid_runtime::held_upload::UploadDir::default_base(),
        };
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
    let request_traces = match request_traces::RequestTraces::from_source(&source) {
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
        action_runs: Arc::default(),
        durable_runs: durable_runs.clone(),
        activity,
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
                        (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({ "error": "not_ready" }))).into_response()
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
        .route("/.well-known/corvid/stream.js", on(MethodFilter::GET, || async {
            ([(axum::http::header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                concat!(include_str!("serve_cmd/stream_renderer.js"), "\n", include_str!("serve_cmd/stream.js")))
        }))
        .route("/openapi.json", on(MethodFilter::GET, serve_openapi));

    if let Some(root) = file.parent().filter(|p| p.ends_with("src")).and_then(|src| src.parent()) {
        for (name, mime) in crate::web_assets::list(root)? {
            let route = format!("/assets/{name}");
            if state.ir.servers.iter().flat_map(http_routes).any(|r| r.path == route && r.method == HttpMethod::Get) {
                anyhow::bail!("GET {route} is already declared and cannot serve a public asset");
            }
            let bytes = Bytes::from(std::fs::read(root.join("assets").join(name))?);
            app = app.route(&route, browser_asset(bytes, mime, false));
        }
    }

    for (name, mime, bytes) in compiled_assets {
        let route = format!("/target/wasm/{name}");
        if state.ir.servers.iter().flat_map(http_routes).any(|r| r.path == route && r.method == HttpMethod::Get) {
            anyhow::bail!("GET {route} is already declared and cannot serve a compiled browser asset");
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
            if route.method == HttpMethod::Get && route.path == "/.well-known/corvid/stream.js" {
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
                webhook: webhook::RouteWebhook::load(route, &state.runtime)?,
            });
            let filter = method_filter(route.method);
            let mr = if route.upload_format.is_some() {
                on(
                    filter,
                    move |State(state): State<Arc<ServeState>>,
                          raw_path: RawPathParams,
                          RawQuery(raw_query): RawQuery,
                          request: axum::extract::Request| {
                        let meta = meta.clone();
                        async move {
                            let (parts, body) = request.into_parts();
                            run_route(
                                state,
                                meta,
                                raw_path,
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
                          raw_path: RawPathParams,
                          RawQuery(raw_query): RawQuery,
                          headers: axum::http::HeaderMap,
                          body: Bytes| {
                        let meta = meta.clone();
                        async move {
                            run_route(
                                state,
                                meta,
                                raw_path,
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
        .fallback(|| async { no_route(StatusCode::NOT_FOUND, "not_found", "no route answers this path") })
        .method_not_allowed_fallback(|| async { no_route(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed", "method not allowed") });
    // A person's browser is shown a failure as a page, on every route.
    app = app.layer(axum::middleware::from_fn_with_state(state.clone(), browser_form::failures_as_pages));
    if access_log {
        app = app.layer(axum::middleware::from_fn(log_request));
    }
    let app = app.with_state(state);

    // HTTP workers evaluate the same nested Corvid calls as the CLI thread.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .thread_stack_size(crate::CLI_STACK_BYTES)
        .enable_all()
        .build()
        .context("build tokio runtime")?;
    let declared_tables = corvid_driver::program_tables(&state_for_banner.ir, &source, file);
    rt.block_on(async move {
        // A table no migration created yet refuses the start, before
        // anything listens: never a failure on the first request.
        missing_tables::refuse_missing_tables(&state_for_banner.ir, &state_for_banner.runtime, &declared_tables).await?;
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
        println!("corvid serve: listening on http://{bound}");
        // The program is compiled once, at start; a reload does not pick up
        // an edit (first-hour audit, macOS stumble 13). Reloading on a source
        // change comes with `corvid dev` (52n).
        println!("  restart `corvid serve` to pick up edits to the source");
        // A served app giving canned answers is never silent about it.
        if let Some(dir) = &answers_dir {
            println!("  model calls answered from recorded answers ({})", dir.display());
        }
        match &data_dir {
            Some(dir) => println!(
                "  durable state (approvals, held requests + sessions) -> {}",
                dir.display()
            ),
            None => println!(
                "  state is in-memory (set CORVID_SERVE_DATA_DIR to persist approvals, held requests + sessions)"
            ),
        }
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
        for server in &state_for_banner.ir.servers {
            for route in http_routes(server) {
                let approves =
                    agent_body_contains_approve(&state_for_banner.ir, &route.handler_agent);
                let tag = if approves {
                    "  (approval-gated -> 202 + queued)"
                } else {
                    ""
                };
                println!("  {:<6} {}{tag}", route.method.as_str(), route.path);
            }
        }
        for action in &state_for_banner.ir.actions {
            println!("  POST   {}{}", corvid_types::action_input::ACTIONS_PATH, action.name);
        }
        if state_for_banner.ir.actions.iter().any(|action| action.assistants.is_some()) {
            println!("  POST   {:<28} -> assistant tools (MCP); each call waits for its person", assistant_endpoint::MCP_PATH);
            println!("  POST   /__confirmations/<id>/confirm|decline -> the person decides their assistant's call");
        }
        println!("  GET    /__approvals                -> pending approvals: a page for approvers, JSON for programs");
        println!("  GET    /__approvals/<id>           -> fetch one pending approval");
        println!("  POST   /__approvals/<id>/approve   -> approve + re-execute the original request");
        println!("  POST   /__approvals/<id>/deny      -> deny + drop the pending invocation");
        println!("  GET    /.well-known/corvid         -> the Application Contract");
        println!("  GET    /openapi.json               -> OpenAPI 3.1");
        if mounts_auth {
            println!("  GET    /auth/<provider>/login      -> begin OAuth login (PKCE + state + nonce)");
            println!("  GET    /auth/<provider>/callback   -> complete login, issue a session cookie");
            println!("  POST   /auth/logout                -> revoke the session + clear the cookie");
            println!("  GET    /auth/session               -> the current authenticated actor");
        }
        if dev_sign_in_served {
            println!("  GET    /auth/dev                   -> development sign-in page");
            println!("corvid serve: WARNING: development sign-in is on. Anyone who can open http://{bound}/auth/dev is signed in as any role; users and sessions are kept in memory only.");
        }
        let (shutdown, requested) = tokio::sync::oneshot::channel();
        let server = std::future::IntoFuture::into_future(
            axum::serve(listener, app).with_graceful_shutdown(async { let _ = requested.await; })
        );
        tokio::pin!(server);
        tokio::select! {
            outcome = &mut server => return outcome.context("serve"),
            signal = shutdown_signal() => signal.context("listen for shutdown signal")?,
        }
        state_for_banner.live_shutdown.send_replace(true);
        let _ = shutdown.send(());
        eprintln!("corvid serve: draining active requests");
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
        match tokio::time::timeout(std::time::Duration::from_secs(30), drain).await {
            Ok(outcome) => outcome.context("drain server"),
            Err(_) => {
                eprintln!("corvid serve: 30-second drain deadline expired");
                Ok(())
            }
        }
    })?;
    Ok(0)
}

/// The answer to a request no route takes: `{"error", "detail"}`.
fn no_route(status: StatusCode, error: &str, detail: &str) -> Response {
    (status, Json(serde_json::json!({ "error": error, "detail": detail }))).into_response()
}

async fn log_request(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use std::io::Write;
    let started = std::time::Instant::now();
    let method = req.method().clone();
    let route = req.extensions().get::<axum::extract::MatchedPath>().cloned();
    let response = next.run(req).await;
    let record = serde_json::json!({
        "event": "http_request",
        "method": method.as_str(),
        "route": route.as_ref().map(|path| path.as_str()),
        "status": response.status().as_u16(),
        "elapsed_ms": started.elapsed().as_millis() as u64,
    });
    let _ = writeln!(std::io::stderr().lock(), "{record}");
    response
}

/// Handle interactive interruption and the termination signal sent by service managers.
async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(windows)]
    {
        let mut interrupt = tokio::signal::windows::ctrl_break()?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = interrupt.recv() => Ok(()),
        }
    }
    #[cfg(not(any(unix, windows)))]
    tokio::signal::ctrl_c().await
}

/// What a program with durable actions must declare to be served: the
/// retention and the count its servers declare (durable action runs DR-1,
/// DC-1), and each durable action's own count (DC-2). `Ok(None)` when it
/// has no durable action.
fn durable_run_settings(
    durable_actions: &[String],
    contract: &corvid_abi::app_contract::ApplicationContract,
    ir: &corvid_ir::IrFile,
    has_data_dir: bool,
) -> Result<Option<DurableSettings>, String> {
    // A count on an action that is not durable would limit nothing: only a
    // durable action's runs wait in the queue.
    if let Some(action) = ir.actions.iter().find(|action| action.runs_at_once.is_some() && !durable_actions.contains(&action.name)) {
        return Err(format!(
            "declares `runs at once:` on the action `{}`, which cannot reach a `with batch` prompt and so does not run as a durable job; only a durable action's runs wait their turn. Remove the line",
            action.name
        ));
    }
    let Some(first) = durable_actions.first() else { return Ok(None) };
    if let Some(open) = contract
        .actions
        .iter()
        .find(|action| durable_actions.contains(&action.callable.name) && action.policy.is_none())
    {
        return Err(format!(
            "has the action `{}`, which can reach a `with batch` prompt and so runs as a durable job, but it requires no sign-in: a durable run runs as the person who starts it. Give it a `requires`",
            open.callable.name
        ));
    }
    if !has_data_dir {
        return Err(format!(
            "has the action `{first}`, which can reach a `with batch` prompt and so runs as a durable job: set `CORVID_SERVE_DATA_DIR` to where its runs are kept, so a restart loses no run and no batch already paid for"
        ));
    }
    let kept = declared_once(ir.servers.iter().filter_map(|server| server.runs_kept_ms), "runs kept:").ok_or_else(|| format!(
        "has the action `{first}`, which can reach a `with batch` prompt and so runs as a durable job: declare how long a finished run's result stays readable, as `runs kept: 168 hours` in a `server` block. Its result can hold a person's data, so it is never kept by default"
    ))??;
    // Durable run concurrency DC-1: how many runs may be busy at once is a
    // load and cost choice, so it is declared, never assumed.
    let at_once = declared_once(ir.servers.iter().filter_map(|server| server.runs_at_once), "runs at once:").ok_or_else(|| format!(
        "has the action `{first}`, which can reach a `with batch` prompt and so runs as a durable job: declare how many of its runs may be busy at once, as `runs at once: 4` in a `server` block, beside `runs kept:`. It is a load and cost choice, so there is no default"
    ))??;
    // Each durable action's own count (DC-2), within the server's; every
    // durable action gets one, so a line removed from the source lifts the
    // limit an earlier start set.
    let mut per_action = Vec::new();
    for name in durable_actions {
        let declared = ir.actions.iter().find(|action| &action.name == name).and_then(|action| action.runs_at_once);
        if let Some(count) = declared.filter(|count| *count > at_once) {
            return Err(format!(
                "declares `runs at once: {count}` on the action `{name}`, more than the server's `runs at once: {at_once}`, so it could never be reached; make it at most {at_once}"
            ));
        }
        per_action.push((name.clone(), declared.unwrap_or(at_once)));
    }
    Ok(Some(DurableSettings { kept_ms: kept, at_once, per_action }))
}

/// The durable-run settings a served program declares.
struct DurableSettings {
    kept_ms: u64,
    at_once: u32,
    /// Each durable action and how many of its runs may be busy at once.
    per_action: Vec<(String, u32)>,
}

/// A durable-run setting declared once for the whole program: `None` when
/// no server declares it, an error when two declare it differently.
fn declared_once<T: PartialEq + Copy>(mut declared: impl Iterator<Item = T>, field: &str) -> Option<Result<T, String>> {
    let first = declared.next()?;
    if declared.all(|other| other == first) {
        Some(Ok(first))
    } else {
        Some(Err(format!(
            "declares `{field}` differently in more than one server; it holds once for the whole program's durable runs, so declare it once"
        )))
    }
}

/// Resolve the durable serve data directory from `CORVID_SERVE_DATA_DIR`
/// (slice 52f). Returns `None` for the in-memory default, or `Some(dir)`
/// after creating the directory. An empty value is treated as unset.
/// The approval queue `corvid serve` keeps in its data directory.
/// `corvid approvals` opens this same file when no other is named.
pub(crate) fn approval_store_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("approvals.sqlite")
}

pub(crate) fn serve_data_dir() -> Result<Option<std::path::PathBuf>, String> {
    match std::env::var("CORVID_SERVE_DATA_DIR") {
        Ok(value) if !value.trim().is_empty() => {
            let dir = std::path::PathBuf::from(value.trim());
            std::fs::create_dir_all(&dir).map_err(|e| {
                format!("could not create CORVID_SERVE_DATA_DIR `{}`: {e}", dir.display())
            })?;
            Ok(Some(dir))
        }
        _ => Ok(None),
    }
}


/// The declared `identity` block, read from the source as every server
/// reads it (`corvid_driver::declared_identity`).
pub(crate) fn declared_identity(source: &str) -> Option<corvid_ast::IdentityDecl> {
    corvid_driver::declared_identity(source)
}

/// Run a literal-arg handler agent and serialize its result to JSON.

/// Per-route metadata captured for the general request handler
/// (slice 52a).
struct RouteMeta {
    form_encoded: bool,
    response_kind: RouteResponseKind,
    /// Name of the synthetic per-route handler agent to invoke.
    handler_agent: String,
    /// Declared path params: `(name, type)` in path order.
    path_params: Vec<corvid_ir::IrRoutePathParam>,
    query_ty: Option<Type>,
    body_ty: Option<Type>,
    /// The `Upload<Format>` format tag when the body is an upload
    /// (slice 52c-2) — drives accepted-MIME enforcement.
    upload_format: Option<String>,
    /// Source-declared upload policy resolved once at startup. `None`
    /// is valid only for a non-upload route; the checker rejects an
    /// upload boundary without an explicit maximum.
    upload_policy: Option<RouteUploadPolicy>,
    /// The handler agent's param names, in order — drives which of
    /// `path`/`query`/`body`/`actor` values are assembled and how.
    param_names: Vec<String>,
    /// The route's HTTP method (slice 52f) — drives CSRF classification
    /// (state-changing methods require the double-submit check).
    method: HttpMethod,
    /// The route's declared path (slice 52f) — recorded in the
    /// authorization-decision audit event.
    route_path: String,
    /// The route's `requires` authorization policy (slice 52f). When
    /// present, it is enforced before the handler runs.
    policy: Option<corvid_ir::IrRoutePolicy>,
    /// Mandatory compiled policy when the route can reach `approve`.
    approval_policy: Option<corvid_ast::ApprovalSpec>,
    /// A verified route's scheme, secret and window (verified webhooks,
    /// B16), resolved at startup. The signature is checked before
    /// anything else runs.
    webhook: Option<webhook::RouteWebhook>,
}

struct RouteUploadPolicy {
    max_bytes: u64,
    accepted_mime: Vec<String>,
    /// `disk_over_mb`: a file past this size is held on disk.
    disk_over_bytes: Option<u64>,
}

/// Live declarations are reached through SUBSCRIBE frames on the page socket.
fn http_routes(server: &corvid_ir::IrServer) -> impl Iterator<Item = &corvid_ir::IrRoute> {
    server.routes.iter().filter(|route| route.response_kind != RouteResponseKind::Live)
}

/// Convert a Corvid route path (`/orders/{id}`) to axum's colon-capture
/// syntax (`/orders/:id`) (slice 52a).
fn corvid_route_to_axum_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            out.push(':');
            for seg in chars.by_ref() {
                if seg == '}' {
                    break;
                }
                out.push(seg);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Bind decoded route captures to the handler's typed path argument.
fn bind_path<'a>(
    params: &[corvid_ir::IrRoutePathParam],
    types_by_id: &HashMap<DefId, &IrType>,
    capture: impl Fn(&str) -> Option<std::borrow::Cow<'a, str>>,
) -> Result<Value, String> {
    let mut fields = Vec::with_capacity(params.len());
    for param in params {
        let name = &param.name;
        let raw = capture(name).ok_or_else(|| format!("{name}: missing or invalid path parameter"))?;
        let value = coerce_str_to_value(&raw, &param.ty, types_by_id).map_err(|error| format!("{name}: {error}"))?;
        fields.push((name.clone(), value));
    }
    Ok(Value::Struct(corvid_driver::StructValue::new(DefId(0), "path", fields)))
}

/// Read request text (a path segment or one query value) as a value of
/// its declared type, through the public JSON decoder, so a `Decimal`,
/// time or plain variant reads exactly as in a JSON body. A type that
/// cannot be request text is refused here as the checker refuses it,
/// never passed on as text where another type was declared.
/// The unauthenticated `actor` placeholder bound in a route body when
/// the route carries a policy (slice 52a). Real session-derived actors
/// land in slices 52e/52f; until then the fields are empty so a body
/// that reads `actor.id` runs, and authorization is not yet enforced.
fn stub_actor_value() -> Value {
    let empty_list = Value::List(corvid_driver::ListValue::new(std::iter::empty::<Value>()));
    Value::Struct(corvid_driver::StructValue::new(
        DefId(0),
        "actor",
        vec![
            ("id".to_string(), Value::String("".into())),
            ("tenant".to_string(), Value::String("".into())),
            ("display_name".to_string(), Value::String("".into())),
            ("roles".to_string(), empty_list.clone()),
            ("permissions".to_string(), empty_list),
        ],
    ))
}

/// Enforce a route's `requires` authorization policy before the handler
/// runs (slice 52f). Returns the authenticated typed `actor` value on
/// success, or a short-circuit `Response` (`401` unauthenticated, `403`
/// unauthorized / CSRF failure). The actor is ALWAYS derived from the
/// verified session — never from anything the request supplies.
#[derive(Clone)]
struct EnforcedRouteActor {
    actor: corvid_runtime::AuthActor,
    value: Value,
}

fn enforce_route_policy(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    method: HttpMethod,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<EnforcedRouteActor, Response> {
    authorized_caller(state, policy, method, route_path, headers).map(enforced_actor)
}

/// The session caller `policy` admits, with the roles and permissions
/// they hold, or the refusal. [`enforce_route_policy`] is this with the
/// caller as the typed `actor` value a handler is bound to.
fn authorized_caller(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    method: HttpMethod,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<corvid_runtime::route_policy::AuthorizedCaller, Response> {
    let Some(ctx) = &state.auth_context else {
        // A policy route cannot compile without an identity block, so this
        // is unreachable in practice; refuse rather than run unguarded.
        return Err(auth_error(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    let trace = format!("route-authz-{}", crate::serve_auth::pkce::random_token());
    let session = cookie_value(headers, &ctx.cookie.name);
    let csrf_cookie = cookie_value(headers, corvid_runtime::route_policy::CSRF_COOKIE);
    let credentials = corvid_runtime::route_policy::SessionCredentials {
        session: session.as_deref(),
        csrf_cookie: csrf_cookie.as_deref(),
        csrf_header: headers.get(corvid_runtime::route_policy::CSRF_HEADER).and_then(|value| value.to_str().ok()),
    };
    corvid_runtime::route_policy::enforce_session(&ctx.auth, &ctx.role_permissions, &ctx.csrf_secret, policy, method.as_str(), route_path, credentials, &trace, epoch_ms())
        .map_err(refused_by_policy)
}

/// The caller the policy verified, with the typed `actor` value its handler
/// is bound to.
fn enforced_actor(caller: corvid_runtime::route_policy::AuthorizedCaller) -> EnforcedRouteActor {
    let value = authenticated_actor_value(&caller.actor, &caller.roles, &caller.permissions);
    EnforcedRouteActor { actor: caller.actor, value }
}

/// The answer to a request the policy refused.
fn refused_by_policy(refusal: corvid_runtime::route_policy::PolicyRefusal) -> Response {
    let status = StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::FORBIDDEN);
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], refusal.public_json().to_string()).into_response()
}

/// A caller presenting a delegation grant (`Authorization: Bearer`, B11):
/// `None` when the request carries no bearer token. The grant must be
/// live (not expired, not revoked) and its person must still exist in
/// its tenant; then the person's own authority is checked fresh against
/// `policy` by the same step a session caller takes. A bearer token is
/// not an ambient credential, so no CSRF check applies. What the grant
/// covers is the caller's to check against the action.
fn enforce_grant(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Option<Result<(EnforcedRouteActor, corvid_runtime::DelegationRecord), Response>> {
    let token = own_origin::single_header(headers, "authorization")?.strip_prefix("Bearer ")?.trim().to_string();
    Some(match &state.auth_context {
        None => Err(auth_error(StatusCode::UNAUTHORIZED, "authentication required")),
        Some(ctx) => corvid_runtime::route_policy::enforce_grant(
            &ctx.auth,
            &ctx.role_permissions,
            policy,
            route_path,
            &token,
            || format!("route-authz-{}", crate::serve_auth::pkce::random_token()),
            epoch_ms(),
        )
        .map(|(caller, grant)| (enforced_actor(caller), grant))
        .map_err(refused_by_policy),
    })
}

/// The person who started a durable run, with their authority over
/// `policy` read afresh (durable action runs DR-2): they must still exist
/// in the same tenant, and their roles and permissions must still satisfy
/// the action, by the same step a session or a grant takes. A run they can
/// no longer start is never run for them.
fn authorize_stored_actor(
    state: &ServeState,
    actor_id: &str,
    tenant_id: &str,
    policy: &corvid_ir::IrRoutePolicy,
    route_path: &str,
) -> Result<EnforcedRouteActor, Response> {
    let Some(ctx) = &state.auth_context else {
        return Err(auth_error(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    let actor = match ctx.auth.get_actor(actor_id) {
        Ok(Some(actor)) if actor.tenant_id == tenant_id => actor,
        _ => return Err(auth_error(StatusCode::FORBIDDEN, "the person who started this run is gone")),
    };
    let summary = corvid_runtime::route_policy::requirement_summary(policy);
    let trace = format!("durable-run-authz-{}", crate::serve_auth::pkce::random_token());
    corvid_runtime::route_policy::authorize_actor(&ctx.auth, &ctx.role_permissions, actor, policy, route_path, &summary, &trace)
        .map(enforced_actor)
        .map_err(refused_by_policy)
}

/// The permission a reviewer must hold to decide an approval (slice
/// 52f-4b). Declared like any other permission in the identity block's
/// `roles:` — there is NO magic reviewer role, and no anonymous fallback.
const APPROVALS_DECIDE_PERMISSION: &str = "approvals.decide";

/// Enforce that the caller may decide an approval (slice 52f-4b). Returns
/// the verified reviewer actor + the still-pending approval record, or a
/// short-circuit `Response`:
/// - `404` unknown approval id, `409` already-decided;
/// - `401` no / invalid / expired / revoked session (no `serve-reviewer`
///   fallback — an unauthenticated caller can never decide);
/// - `403` CSRF failure, missing `approvals.decide` permission,
///   cross-tenant approval, or self-approval (separation of duties).
///
/// Every outcome is recorded as a redacted `route.authz` audit event; the
/// durable decision record itself is written by the queue transition the
/// caller runs next.
fn enforce_approval_reviewer(
    state: &ServeState,
    id: &str,
    method: HttpMethod,
    headers: &axum::http::HeaderMap,
) -> Result<(corvid_runtime::AuthActor, corvid_runtime::approval_queue::ApprovalQueueRecord), Response>
{
    use corvid_runtime::{
        authorize_route, verify_csrf_double_submit, CsrfRequestMethod, RouteAuthzOutcome,
        RoutePolicyRequirement,
    };

    // 404 / 409 first — an unknown or already-decided id needs no auth.
    let record = match state.approval_queue.get(id) {
        Ok(Some(record)) if record.status == "pending" => record,
        Ok(Some(record)) => {
            return Err((
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "approval_already_decided",
                    "id": id,
                    "status": record.status,
                })),
            )
                .into_response());
        }
        Ok(None) => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "approval_not_found", "id": id })),
            )
                .into_response());
        }
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "approval_queue_get_failed", "detail": e.to_string() })),
            )
                .into_response());
        }
    };

    // Authentication is mandatory — no identity block means no way to
    // authenticate a reviewer, so no one may decide.
    let Some(ctx) = &state.auth_context else {
        return Err(auth_error(
            StatusCode::UNAUTHORIZED,
            "approval decisions require an authenticated reviewer",
        ));
    };
    let route = format!("POST /__approvals/{id}");
    let summary = format!("permission:{APPROVALS_DECIDE_PERMISSION}");
    let trace = format!("approval-authz-{}", crate::serve_auth::pkce::random_token());
    let at = epoch_ms();
    let deny_401 = || -> Response {
        let _ = ctx
            .auth
            .record_authorization_decision(&route, None, None, &summary, false, &trace);
        auth_error(StatusCode::UNAUTHORIZED, "authentication required")
    };

    // 1. Session.
    let Some(token) = cookie_value(headers, &ctx.cookie.name) else {
        return Err(deny_401());
    };
    let resolution = match ctx.auth.resolve_session_cookie(&token, &trace, at) {
        Ok(resolution) => resolution,
        Err(_) => return Err(deny_401()),
    };
    let actor = resolution.actor;
    let deny_403 = |reason: &str| -> Response {
        let _ = ctx.auth.record_authorization_decision(
            &route,
            Some(&actor.id),
            Some(&actor.tenant_id),
            &summary,
            false,
            &trace,
        );
        auth_error(StatusCode::FORBIDDEN, reason)
    };

    // 2. CSRF double-submit (approve/deny are mutations).
    if CsrfRequestMethod::classify(method.as_str()) == CsrfRequestMethod::StateChanging {
        let csrf_cookie = cookie_value(headers, "corvid_csrf");
        let csrf_header = headers
            .get("x-csrf-token")
            .and_then(|value| value.to_str().ok());
        if verify_csrf_double_submit(
            CsrfRequestMethod::StateChanging,
            csrf_header,
            csrf_cookie.as_deref(),
            &ctx.csrf_secret,
        )
        .is_err()
        {
            // Recorded as every other refusal here is; the answer adds what to do.
            let _ = deny_403("csrf validation failed");
            let body = serde_json::json!({ "error": "csrf validation failed", "detail": corvid_runtime::route_policy::CSRF_HOW_TO_SEND });
            return Err((StatusCode::FORBIDDEN, [(axum::http::header::CONTENT_TYPE, "application/json")], body.to_string()).into_response());
        }
    }

    // 3. Same-tenant reviewer.
    if actor.tenant_id != record.tenant_id {
        return Err(deny_403("cross-tenant approval"));
    }

    // 4. The route's source-declared reviewer role AND the ordinary
    // `approvals.decide` permission. The old implementation checked
    // only the permission and later copied `record.required_role` into
    // the transition context, effectively fabricating role membership.
    let roles = match ctx.auth.actor_roles(&actor.id) {
        Ok(roles) => roles,
        Err(_) => return Err(deny_403("authorization failed")),
    };
    if !roles.iter().any(|role| role == &record.required_role) {
        return Err(deny_403("reviewer lacks the approval's required role"));
    }
    let requirement = RoutePolicyRequirement {
        authenticated: true,
        roles: Vec::new(),
        permissions: vec![APPROVALS_DECIDE_PERMISSION.to_string()],
    };
    if let RouteAuthzOutcome::Denied(_) = authorize_route(&roles, &ctx.role_permissions, &requirement)
    {
        return Err(deny_403("reviewer lacks the approvals.decide permission"));
    }

    // 5. Separation of duties — a requester cannot approve their own request.
    if actor.id == record.requester_actor_id {
        return Err(deny_403("a requester cannot decide their own approval"));
    }

    let _ = ctx.auth.record_authorization_decision(
        &route,
        Some(&actor.id),
        Some(&actor.tenant_id),
        &summary,
        true,
        &trace,
    );
    Ok((actor, record))
}

/// The authenticated typed `actor` value bound into a policy route's
/// handler (slice 52f) — id / tenant / display_name plus the actor's
/// held roles and effective permissions.
fn authenticated_actor_value(
    actor: &corvid_runtime::AuthActor,
    roles: &[String],
    permissions: &[String],
) -> Value {
    let to_list = |items: &[String]| {
        Value::List(corvid_driver::ListValue::new(
            items.iter().map(|s| Value::String(s.clone().into())),
        ))
    };
    Value::Struct(corvid_driver::StructValue::new(
        DefId(0),
        "actor",
        vec![
            ("id".to_string(), Value::String(actor.id.clone().into())),
            ("tenant".to_string(), Value::String(actor.tenant_id.clone().into())),
            (
                "display_name".to_string(),
                Value::String(actor.display_name.clone().into()),
            ),
            ("roles".to_string(), to_list(roles)),
            ("permissions".to_string(), to_list(permissions)),
        ],
    ))
}

/// A JSON error `Response` with the given status (slice 52f). The body is
/// deliberately generic — the specific reason is in the audit log, not
/// leaked to the caller.
fn auth_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        format!("{{\"error\":\"{message}\"}}"),
    )
        .into_response()
}

/// Read a cookie value out of the request `Cookie` header (slice 52f).
fn cookie_value(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    corvid_runtime::route_policy::cookie_value(raw, name)
}

/// Milliseconds since the Unix epoch (slice 52f).
fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Execute a declared route: parse path params / query struct / typed
/// body from the request, then invoke the route's synthetic handler
/// agent with `[path, query?, body?, actor?]` in its declared param
/// order (slice 52a).
async fn run_route(
    state: Arc<ServeState>,
    meta: Arc<RouteMeta>,
    raw_path: RawPathParams,
    raw_query: String,
    headers: axum::http::HeaderMap,
    body: RouteRequestBody,
) -> Response {
    // Verified webhooks (B16): a provider's signature is checked over the
    // exact bytes that arrived before anything else reads the request.
    // The checker refuses `requires` and uploads on a verified route, so
    // the body is always buffered here.
    if let Some(webhook) = &meta.webhook {
        let RouteRequestBody::Buffered(bytes) = &body else {
            return internal_error("request_body_mode_mismatch", "a verified route reached the streaming upload path");
        };
        if let Err(refused) = webhook.verify(&state.runtime, &meta.route_path, &headers, bytes, epoch_ms()) {
            return refused;
        }
    }

    // Slice 52f: enforce the route's `requires` policy BEFORE parsing the
    // body, assembling args, or executing any handler or effect. On
    // success it yields the authenticated typed `actor`; a missing/invalid
    // session is 401, insufficient authority (or a CSRF failure) is 403.
    let enforced_actor = match &meta.policy {
        Some(policy) if policy.requires_auth() => {
            // A browser's form carries the CSRF token in its reserved
            // field, since a plain form cannot send a header; a program
            // sends the header. The one double-submit check reads either.
            let checked = match &body {
                RouteRequestBody::Buffered(bytes) => browser_form::with_form_csrf(&headers, bytes),
                _ => headers.clone(),
            };
            match enforce_route_policy(&state, policy, meta.method, &meta.route_path, &checked) {
                Ok(actor) => Some(actor),
                Err(resp) => return resp,
            }
        }
        _ => None,
    };

    let types_by_id: HashMap<DefId, &IrType> =
        state.ir.types.iter().map(|t| (t.id, t)).collect();

    // Path params → a `path` struct value.
    let path_lookup: HashMap<&str, &str> = raw_path.iter().collect();
    let path_value = match bind_path(&meta.path_params, &types_by_id, |name| path_lookup.get(name).copied().map(Into::into)) {
        Ok(value) => value,
        Err(error) => return bad_request("invalid_path_param", &error),
    };

    // Query string → the declared query struct value.
    let query_value = match &meta.query_ty {
        Some(ty) => match holding_rules(&state, "invalid_query", || urlencoded_record(&raw_query, ty, &types_by_id, "query")) {
            Ok(Ok(v)) => Some(v),
            Ok(Err(e)) => return bad_request("invalid_query", &e),
            Err(refused) => return refused,
        },
        None => None,
    };

    // Request body → the declared body value. An `Upload<Format>` body
    // is parsed from the multipart request (slice 52c-2); every other
    // body type is typed JSON.
    let body_value = match &meta.body_ty {
        Some(ty) if meta.form_encoded => {
            let media_type = headers.get(axum::http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                .unwrap_or("").trim();
            if !media_type.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
                return (StatusCode::UNSUPPORTED_MEDIA_TYPE, Json(serde_json::json!({
                    "error": "unsupported_media_type", "detail": "expected application/x-www-form-urlencoded"
                }))).into_response();
            }
            let RouteRequestBody::Buffered(bytes) = body else {
                return internal_error("request_body_mode_mismatch", "form requires a buffered body");
            };
            let Ok(text) = std::str::from_utf8(&bytes) else {
                return bad_request("invalid_form", "form body must be UTF-8");
            };
            match holding_rules(&state, "invalid_form", || urlencoded_record(text, ty, &types_by_id, "form")) {
                Ok(Ok(value)) => Some(value),
                Ok(Err(err)) => return bad_request("invalid_form", &err),
                Err(refused) => return refused,
            }
        }
        Some(Type::Upload(_)) => {
            let Some(policy) = &meta.upload_policy else {
                return internal_error(
                    "upload_policy_missing",
                    "compiled upload route reached runtime without its required policy",
                );
            };
            let RouteRequestBody::StreamingUpload(body) = body else {
                return internal_error(
                    "upload_body_not_streaming",
                    "compiled upload route reached a non-streaming request path",
                );
            };
            match parse_multipart_upload(
                &headers,
                body,
                meta.upload_format.as_deref(),
                policy,
                state.held_uploads.as_deref(),
            )
            .await
            {
                Ok(v) => Some(v),
                Err(resp) => return resp,
            }
        }
        // `body Bytes`: the bytes exactly as they arrived, whatever their
        // media type, for a signature or a format the program reads itself.
        Some(Type::Bytes) => {
            let RouteRequestBody::Buffered(body) = body else {
                return internal_error(
                    "request_body_mode_mismatch",
                    "non-upload route reached the streaming upload request path",
                );
            };
            Some(Value::Bytes(corvid_crypto::Bytes::new(&body)))
        }
        Some(ty) => {
            let RouteRequestBody::Buffered(body) = body else {
                return internal_error(
                    "request_body_mode_mismatch",
                    "non-upload route reached the streaming upload request path",
                );
            };
            let json: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(j) => j,
                Err(e) => return bad_request("invalid_json", &e.to_string()),
            };
            // Route bodies follow the published contract, which declares
            // `additionalProperties: false`, so undeclared keys are refused.
            // A verified route's body is the provider's payload, which the
            // provider defines and adds fields to without notice, as with
            // `T.from_json` on an outside API; its declared fields are read
            // and the rest skipped.
            let unknown = if meta.webhook.is_some() { UnknownFields::Ignore } else { UnknownFields::Reject };
            match holding_rules(&state, "invalid_body", || decode_public_json(&json, ty, &types_by_id, unknown)) {
                Ok(Ok(v)) => Some(v),
                Ok(Err(e)) => return invalid_body(&e),
                Err(refused) => return refused,
            }
        }
        None => None,
    };

    // Assemble args in the handler agent's declared param order.
    let mut args: Vec<Value> = Vec::new();
    for name in &meta.param_names {
        match name.as_str() {
            "path" => args.push(path_value.clone()),
            "query" => args.push(query_value.clone().unwrap_or(Value::Nothing)),
            "body" => args.push(body_value.clone().unwrap_or(Value::Nothing)),
            "actor" => args.push(
                enforced_actor
                    .as_ref()
                    .map(|enforced| enforced.value.clone())
                    .unwrap_or_else(stub_actor_value),
            ),
            _ => {}
        }
    }

    let request_runtime = request_runtime(
        &state,
        enforced_actor.as_ref(),
        meta.approval_policy.as_ref(),
        format!("{} {}", meta.method.as_str(), meta.route_path),
    );
    let outcome = run_ir_with_runtime(
        &state.ir,
        Some(&meta.handler_agent),
        args.clone(),
        &request_runtime,
    )
    .await;
    capture_pending_invocation_if_queued(&state, &meta.handler_agent, &args, &outcome);
    let route = format!("{} {}", meta.method.as_str(), meta.route_path);
    let response = finish(outcome, meta.response_kind, &state.page_scripts, reply_encoding(&state, &meta.handler_agent), route);
    with_run_header(&state, &request_runtime, response)
}

/// The runtime one request runs on. A signed-in request to a route or an
/// action with an `@approval(...)` policy queues each `approve` it
/// reaches under that policy, with the verified caller as requester; any
/// other request keeps the process runtime, whose approver says no. When
/// the program records its requests (`traces:`, lineage L3b), the request
/// gets a run of its own, whose first event names the route.
fn request_runtime(
    state: &ServeState,
    enforced: Option<&EnforcedRouteActor>,
    policy: Option<&corvid_ast::ApprovalSpec>,
    label: String,
) -> Runtime {
    let runtime = approval_runtime(state, enforced, policy, label.clone());
    let Some(traces) = &state.request_traces else { return runtime };
    let runtime = runtime.with_tracer(traces.open_run());
    let (method, route) = label.split_once(' ').unwrap_or(("", label.as_str()));
    runtime.emit_host_event(
        corvid_runtime::ROUTE_REQUEST_EVENT,
        serde_json::json!({ "method": method, "route": route }),
    );
    runtime
}

/// The response to a request, with its run id in `Corvid-Run` when the
/// program records its requests.
fn with_run_header(state: &ServeState, runtime: &Runtime, mut response: Response) -> Response {
    if let Some(traces) = &state.request_traces {
        if let Ok(value) = axum::http::HeaderValue::from_str(runtime.tracer().run_id()) {
            response.headers_mut().insert(request_traces::RUN_HEADER, value);
        }
        // The request's run is finished: send it to the declared
        // collector, if any (lineage L4).
        traces.export_finished(runtime.tracer().path().to_path_buf());
    }
    response
}

fn approval_runtime(
    state: &ServeState,
    enforced: Option<&EnforcedRouteActor>,
    policy: Option<&corvid_ast::ApprovalSpec>,
    label: String,
) -> Runtime {
    match (enforced, policy) {
        (Some(enforced), Some(policy)) => state.runtime.with_approver(Arc::new(QueueApprover::new(
            state.approval_queue.clone(),
            ApprovalRequester {
                actor_id: enforced.actor.id.clone(),
                tenant_id: enforced.actor.tenant_id.clone(),
            },
            ApprovalQueuePolicy {
                route: label,
                required_role: policy.role.clone(),
                risk_level: policy.risk.clone(),
                data_class: policy.data.clone(),
                expires_in_ms: policy.expires_ms,
                max_cost_usd: policy.max_cost_usd,
                irreversible: policy.irreversible,
            },
        ))),
        _ => state.runtime.clone(),
    }
}

enum RouteRequestBody {
    Buffered(Bytes),
    StreamingUpload(Body),
}

/// Parse a multipart/form-data request into an `Upload<Format>` value
/// (slice 52c-2). Takes the FIRST file part, enforces the format's
/// accepted-MIME set and the max-size limit, and builds a struct value
/// carrying `filename` / `content_type` / `size` / `bytes` for the
/// `Upload` accessor methods. Returns a structured 400 on any
/// violation.
async fn parse_multipart_upload(
    headers: &axum::http::HeaderMap,
    body: Body,
    format: Option<&str>,
    policy: &RouteUploadPolicy,
    held_uploads: Option<&corvid_runtime::held_upload::UploadDir>,
) -> Result<Value, Response> {
    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let boundary = match multer::parse_boundary(content_type) {
        Ok(b) => b,
        Err(_) => {
            return Err(bad_request(
                "invalid_upload",
                "expected a multipart/form-data request with a boundary",
            ))
        }
    };

    // Stream multipart data directly from the request body. This avoids
    // Axum's generic Bytes-extractor ceiling silently overriding the
    // source-declared upload policy, and lets Corvid stop reading as soon
    // as the declared file limit is crossed.
    let mut multipart = multer::Multipart::new(body.into_data_stream(), boundary);

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => {
                return Err(bad_request(
                    "invalid_upload",
                    "no file part found in the multipart request",
                ))
            }
            Err(e) => return Err(bad_request("invalid_upload", &e.to_string())),
        };
        // The upload is the first part that carries a file name; plain
        // form fields are skipped.
        let Some(filename) = field.file_name().map(|s| s.to_string()) else {
            continue;
        };
        let content_type = field
            .content_type()
            .map(|m| m.essence_str().to_string())
            .unwrap_or_default();

        // The accepted MIME set is the contract's single source of truth
        // (slice 52c-2) — every well-known format tag maps to its media
        // types, and an unknown/custom tag falls back to
        // `application/octet-stream`, so the runtime enforces exactly
        // what the contract advertised (never accepts a type the
        // frontend picker was told to reject).
        if !policy.accepted_mime.iter().any(|m| *m == content_type) {
            return Err(bad_request(
                "unsupported_media_type",
                &format!(
                    "`{content_type}` is not accepted for Upload<{}>; expected one of: {}",
                    format.unwrap_or("Format"),
                    policy.accepted_mime.join(", ")
                ),
            ));
        }

        // In memory up to `disk_over_mb`; past it, the file moves to a
        // private temporary file and the rest streams there, so memory per
        // request stays bounded by the threshold (U2). A writer dropped
        // before it finishes (a refusal, an error, a cancelled request)
        // deletes its file.
        let mut field = field;
        let mut data = Vec::new();
        let mut held: Option<corvid_runtime::held_upload::HeldUploadWriter> = None;
        let mut observed: u64 = 0;
        let disk_failure = |e: std::io::Error| {
            eprintln!("corvid serve: an upload could not be held on disk: {e}");
            internal_error("upload_storage_failed", "the upload could not be stored")
        };
        loop {
            let chunk = match field.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(e) => return Err(bad_request("invalid_upload", &e.to_string())),
            };
            observed = observed.saturating_add(chunk.len() as u64);
            if observed > policy.max_bytes {
                return Err(bad_request(
                    "upload_too_large",
                    &format!(
                        "upload exceeded the declared limit of {} bytes",
                        policy.max_bytes
                    ),
                ));
            }
            if held.is_none() && policy.disk_over_bytes.is_some_and(|over| observed > over) {
                // Checked at startup: a route declaring `disk_over_mb`
                // opens the directory or the server does not start.
                let Some(dir) = held_uploads else {
                    return Err(internal_error("upload_storage_missing", "the upload directory was not opened"));
                };
                let writer = dir.writer().map_err(disk_failure)?;
                held = Some(write_held(writer, std::mem::take(&mut data).into()).await.map_err(disk_failure)?);
            }
            match held.take() {
                Some(writer) => held = Some(write_held(writer, chunk).await.map_err(disk_failure)?),
                None => data.extend_from_slice(&chunk),
            }
        }

        let (size, content) = match held {
            Some(writer) => {
                let file = tokio::task::spawn_blocking(move || writer.finish())
                    .await
                    .map_err(|e| disk_failure(std::io::Error::other(e)))?
                    .map_err(disk_failure)?;
                (file.size(), ("file".to_string(), Value::HeldUpload(Arc::new(file))))
            }
            // One shared buffer, not one value per byte: a 10 MB file is
            // 10 MB in memory, as the declared `max_bytes` assumes.
            None => (data.len() as u64, ("bytes".to_string(), Value::Bytes(corvid_crypto::Bytes::from(data)))),
        };
        let upload = corvid_driver::StructValue::new(
            DefId(0),
            "Upload",
            vec![
                ("filename".to_string(), Value::String(filename.into())),
                (
                    "content_type".to_string(),
                    Value::String(content_type.into()),
                ),
                ("size".to_string(), Value::Int(i64::try_from(size).unwrap_or(i64::MAX))),
                content,
            ],
        );
        return Ok(Value::Struct(upload));
    }
}

/// Append `chunk` to a held upload on the blocking pool, so a disk write
/// never stalls the threads serving other requests.
async fn write_held(
    mut writer: corvid_runtime::held_upload::HeldUploadWriter,
    chunk: Bytes,
) -> std::io::Result<corvid_runtime::held_upload::HeldUploadWriter> {
    tokio::task::spawn_blocking(move || writer.write(&chunk).map(|()| writer))
        .await
        .map_err(std::io::Error::other)?
}

/// If the dispatch outcome surfaced an `ApprovalQueued` from the
/// runtime, stash the agent name + args under that approval id so
/// `/__approvals/:id/approve` can re-execute the original request.
/// No-op for any other outcome (200 success, 403 deny, 500 error).
fn capture_pending_invocation_if_queued(
    state: &Arc<ServeState>,
    agent: &str,
    args: &[Value],
    outcome: &Result<Value, RunError>,
) {
    let approval_id = match outcome {
        Err(RunError::Interp(e)) => match approval_queued_id(&e.kind) {
            Some(id) => id.to_string(),
            None => return,
        },
        _ => return,
    };
    let Some(agent) = state.ir.agents.iter().find(|candidate| candidate.name == agent) else {
        eprintln!("corvid serve: approval `{approval_id}` was queued by `{agent}`, which the program does not declare");
        return;
    };
    // Startup refuses an entry point whose request could not be stored, so
    // a failure here is the store itself; the approval then answers 409
    // when decided, and the log says why.
    if let Err(error) = state.held_requests.hold(&approval_id, agent, args) {
        eprintln!("corvid serve: could not hold the request for approval `{approval_id}`: {error}");
    }
}

/// Map a handler outcome to an HTTP response: 200 with HTML, JSON or SSE on success,
/// 202 + `{"approval_id":"..."}` when an `approve` boundary queued
/// (slice `E0-serve-5`), 403 when an `approve` boundary denied (kept
/// for the case where a non-queue approver is wired in — defensive),
/// 500 otherwise.
/// How a handler's reply becomes public JSON: the encoder follows the
/// handler's declared return type through the program's declarations.
#[derive(Clone)]
struct ReplyEncoding {
    ty: Type,
    types: Arc<Vec<IrType>>,
}

impl ReplyEncoding {
    fn encode(&self, value: &Value, ty: &Type) -> Result<serde_json::Value, String> {
        let types_by_id: HashMap<DefId, &IrType> = self.types.iter().map(|t| (t.id, t)).collect();
        encode_public_json(value, ty, &types_by_id)
    }
}

/// The answer to an approved request, for the reviewer who approved it:
/// what the request returned, and `result_kind: "page"` beside it when the
/// request was to a route that answers a page, so a reader knows the text
/// is a document and not a sentence.
fn approved_answer(state: &ServeState, agent: &str, status: &str, detail: Option<String>, result: serde_json::Value) -> serde_json::Value {
    let mut answer = serde_json::json!({ "status": status, "result": result });
    if let Some(detail) = detail {
        answer["detail"] = serde_json::json!(detail);
    }
    let page = state.ir.servers.iter().flat_map(|server| &server.routes).any(|route| route.handler_agent == agent && route.response_kind == RouteResponseKind::Html);
    if page {
        answer["result_kind"] = serde_json::json!("page");
    }
    answer
}

fn reply_encoding(state: &ServeState, agent: &str) -> ReplyEncoding {
    let ty = state
        .ir
        .agents
        .iter()
        .find(|candidate| candidate.name == agent)
        .map(|candidate| candidate.return_ty.clone())
        .unwrap_or(Type::Unknown);
    ReplyEncoding { ty, types: state.declared_types.clone() }
}

fn finish(
    outcome: Result<Value, RunError>,
    response_kind: RouteResponseKind,
    page_scripts: &browser_asset::PageScripts,
    reply: ReplyEncoding,
    route: String,
) -> Response {
    match outcome {
        // A Stream-returning handler answers with Server-Sent Events in
        // the one stream protocol (`chunk`, `completed`, `failed`).
        Ok(Value::Stream(stream)) => {
            let stream_ty = reply.ty.clone();
            route_stream::route_stream_response(stream, &stream_ty, reply, route)
        }
        Ok(Value::String(html)) if response_kind == RouteResponseKind::Html => {
            let mut document = html.to_string();
            page_scripts.attach(&mut document);
            // A value of the look the page declares and Corvid cannot use
            // is not put back to the default: the page is not sent.
            if let Err(why) = browser_asset::with_the_look_it_declares(&mut document) {
                eprintln!("corvid serve: {route}: {why}");
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("This page could not be shown: {why}.")).into_response();
            }
            // A page that moves the browser on is a redirect to a program
            // too: `303` and where to, with the page still its body.
            if let Some(destination) = moved_on::destination(&document) {
                if let Ok(location) = axum::http::HeaderValue::from_str(&destination) {
                    return (StatusCode::SEE_OTHER, [(axum::http::header::LOCATION, location)], axum::response::Html(document)).into_response();
                }
            }
            axum::response::Html(document).into_response()
        }
        // `-> audio mp3`, `-> image png` (routes with media MR-1): the raw
        // bytes with the format's media type, after checking they are that
        // format, so a route never sends something other than it promises.
        Ok(value) if matches!(response_kind, RouteResponseKind::Media(_)) => {
            let RouteResponseKind::Media(media) = response_kind else { unreachable!("matched above") };
            let promised = media.format().media_type;
            let Value::Bytes(bytes) = value else {
                return internal_error("media_response_not_bytes", &format!("the route answers `{promised}` and its body gave a {}", value.type_name()));
            };
            let found = match media.kind() {
                corvid_ast::MediaKind::Audio => corvid_runtime::audio_media_type(bytes.as_slice()),
                corvid_ast::MediaKind::Image => corvid_runtime::image_media_type(bytes.as_slice()),
            };
            if found != Some(promised) {
                let what = found.map_or_else(|| format!("bytes that are not {}", media.kind().word()), |found| format!("`{found}`"));
                return internal_error("media_response_format", &format!("the route answers `{promised}` and its body gave {what}"));
            }
            ([(axum::http::header::CONTENT_TYPE, promised)], bytes.as_slice().to_vec()).into_response()
        }
        Ok(value) => match reply.encode(&value, &reply.ty) {
            Ok(body) => (StatusCode::OK, Json(body)).into_response(),
            Err(reason) => internal_error("unencodable_response", &reason),
        },
        Err(RunError::Interp(e)) => {
            if let Some(approval_id) = approval_queued_id(&e.kind) {
                let approval_id = approval_id.to_string();
                return (
                    StatusCode::ACCEPTED,
                    [(
                        axum::http::header::LOCATION,
                        format!("/__approvals/{approval_id}"),
                    )],
                    Json(serde_json::json!({
                        "approval_id": approval_id,
                        "status": "pending",
                        "poll": format!("/__approvals/{approval_id}"),
                        "detail": "this write is approval-gated; a pending approval has been queued. Poll the `poll` URL for the decision.",
                    })),
                )
                    .into_response();
            }
            if is_approval_denied(&e.kind) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "approval_required",
                        "detail": "this write is approval-gated and the approver denied it.",
                    })),
                )
                    .into_response();
            }
            failure_response(&route, &RunError::Interp(e))
        }
        Err(err) => failure_response(&route, &err),
    }
}

/// An ordinary route's failure answer: the public `{error, detail}` body
/// with its status, and the full error in the server log.
fn failure_response(route: &str, err: &RunError) -> Response {
    let failure = public_failure(err);
    log_failure(route, &failure, &err.user_facing_detail());
    let status = StatusCode::from_u16(failure.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(failure.body())).into_response()
}

/// If the interpreter error carries an `ApprovalQueued` from the
/// runtime, return the approval id so `finish` can answer 202.
fn approval_queued_id(kind: &InterpErrorKind) -> Option<&str> {
    match kind {
        InterpErrorKind::Runtime(RuntimeError::ApprovalQueued { approval_id }) => {
            Some(approval_id.as_str())
        }
        _ => None,
    }
}

/// An `approve` boundary denial — either the interpreter's own
/// `ApprovalDenied` or the corvid-runtime approver's `ApprovalDenied`
/// (a deny bubbles up through the runtime boundary as the latter).
fn is_approval_denied(kind: &InterpErrorKind) -> bool {
    matches!(kind, InterpErrorKind::ApprovalDenied(_))
        || matches!(
            kind,
            InterpErrorKind::Runtime(RuntimeError::ApprovalDenied { .. })
        )
}

/// Authenticate an approval-control-plane read. The authority is the
/// same declared permission used for decisions; GET needs no CSRF but
/// still resolves a fresh, non-revoked session on every request.
fn enforce_approval_read(
    state: &ServeState,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<corvid_runtime::AuthActor, Response> {
    let policy = corvid_ir::IrRoutePolicy {
        authenticated: true,
        roles: Vec::new(),
        permissions: vec![APPROVALS_DECIDE_PERMISSION.to_string()],
    };
    enforce_route_policy(state, &policy, HttpMethod::Get, route_path, headers)
        .map(|enforced| enforced.actor)
}

/// `GET /__approvals` — list pending approvals for the verified
/// operator's tenant. No process-global tenant or cross-tenant scan.
async fn list_approvals(
    State(state): State<Arc<ServeState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let actor = match enforce_approval_read(&state, "/__approvals", &headers) {
        Ok(actor) => actor,
        Err(response) => return response,
    };
    // What is to be approved is listed with its arguments, not only its
    // name. Arguments that cannot be read fail the listing: a reviewer is
    // never shown a request with them silently left out.
    let listed = state.approval_queue.list_by_tenant(&actor.tenant_id).and_then(|records| {
        records
            .into_iter()
            .filter(|r| r.status == "pending")
            .map(|r| {
                let arguments = state.approval_queue.arguments(&r.tenant_id, &r.id)?;
                Ok((r, arguments))
            })
            .collect::<Result<Vec<_>, corvid_runtime::RuntimeError>>()
    });
    match listed {
        // A person's browser gets the page; a program gets the JSON.
        Ok(waiting) if browser_form::accepts_page(&headers) => {
            let waiting: Vec<approvals_page::Waiting> = waiting
                .into_iter()
                .map(|(r, arguments)| approvals_page::Waiting {
                    own: r.requester_actor_id == actor.id,
                    id: r.id,
                    action: r.action,
                    arguments,
                    requester: r.requester_actor_id,
                    created_ms: r.created_ms,
                    expires_ms: r.expires_ms,
                    risk: r.risk_level,
                    data: r.data_class,
                    max_cost: r.max_cost_usd.to_string(),
                    irreversible: r.irreversible,
                })
                .collect();
            let csrf = cookie_value(&headers, corvid_runtime::route_policy::CSRF_COOKIE);
            approvals_page::page(&waiting, &actor.display_name, csrf.as_deref(), epoch_ms())
        }
        Ok(waiting) => {
            let entries: Vec<serde_json::Value> = waiting
                .iter()
                .map(|(r, arguments)| {
                    serde_json::json!({
                        "id": r.id,
                        "action": r.action,
                        "arguments": arguments,
                        "status": r.status,
                        "tenant_id": r.tenant_id,
                        "requester_actor_id": r.requester_actor_id,
                        "created_ms": r.created_ms,
                        "expires_ms": r.expires_ms,
                    })
                })
                .collect();
            (StatusCode::OK, Json(serde_json::json!({ "approvals": entries }))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": "approval_queue_list_failed",
                "detail": e.to_string(),
            })),
        )
            .into_response(),
    }
}

/// `POST /__approvals/:id/approve` — slice `serve-6`. Reviewer marks the
/// approval granted; the server transitions the queue record, looks
/// up the pending invocation captured at queue time, re-runs the
/// agent under an always-yes approver (the approval is already
/// granted at this layer, so the inner `approve` boundary must pass
/// without re-queuing), and returns the agent's result. Errors:
/// 404 if the approval doesn't exist, 409 if already decided or no
/// pending invocation linked, 500 if the queue transition or the
/// re-execution itself failed.
async fn approve_approval(
    State(state): State<Arc<ServeState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    // The approver's page posts a plain form, which carries the CSRF
    // token in its reserved field; a program sends the header. Either
    // way the one double-submit check reads it. A browser is then shown
    // what happened as a page.
    let checked = browser_form::with_form_csrf(&headers, &body);
    let answer = approve_decision(state, id, checked).await;
    if browser_form::wants_page(&headers) {
        return approvals_page::decision_page(answer, "Approved").await;
    }
    answer
}

async fn approve_decision(state: Arc<ServeState>, id: String, headers: axum::http::HeaderMap) -> Response {
    // Slice 52f-4b: only a verified reviewer — a valid session, the
    // `approvals.decide` permission, the approval's own tenant, and NOT
    // the requester — may decide, with a CSRF double-submit. This
    // short-circuits 404 (unknown) / 409 (already decided) / 401 / 403.
    let (reviewer, record) =
        match enforce_approval_reviewer(&state, &id, HttpMethod::Post, &headers) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };

    // One decision at a time: the held request must run for one approval
    // only, and a denial must not land while an approval is running it.
    let Some(_claim) = state.decision_claims.claim(&id) else {
        return decision_in_progress(&id);
    };

    // The queue's own authorization runs BEFORE the held request does: the
    // request's side effect cannot be undone, so an approval past its
    // expiry, or one delegated to someone else, must never run it. The
    // transition below checks the same rule again, but only after the run.
    if let Some(refused) = refuse_before_running(&state, &id, &reviewer, &record) {
        return refused;
    }

    // 33Q2 — peek the pending invocation BEFORE transitioning the
    // queue. If the handler errors, the approval stays at `pending`
    // so the reviewer can retry without re-granting; the invocation
    // stays held for the retry path. Pre-33Q2,
    // `queue.approve()` ran first and then the invocation was
    // pop'd unconditionally — a handler 500 left the approval
    // permanently `approved` AND the invocation gone, so neither
    // /approve (409 already-decided) nor a re-POST of the original
    // request (would create a NEW approval — silently double-
    // billing the reviewer's authorization) could recover. That's
    // the regression anonymous-2026-06-04 P1.2 documented.
    //
    // The invocation is CLONED, not removed; removal only happens
    // after the queue transition succeeds (which itself only runs
    // after the handler succeeds).
    // Held beside the approval queue, so it is here after a restart when a
    // data directory is set (durable held requests HR-1), and read back
    // against the program as it is now.
    let invocation = match state.held_requests.get(&id, &state.ir.agents, &state.ir.types) {
        Some(Ok(held)) => held,
        Some(Err(held_requests::CannotRestore::Changed(why))) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "held_request_changed",
                    "id": id,
                    "detail": format!("the program changed since this request was held, so it does not run: {why}. Deny it, and send the request again."),
                })),
            )
                .into_response();
        }
        Some(Err(held_requests::CannotRestore::Store(why))) => {
            eprintln!("corvid serve: could not read the request held for approval `{id}`: {why}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "held_request_unreadable", "id": id })),
            )
                .into_response();
        }
        None => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "no_pending_invocation",
                    "id": id,
                    "detail": "approval is pending but no request is held for it, so there is nothing to run. Without CORVID_SERVE_DATA_DIR a held request lives only in the process that queued it; deny the approval and send the request again.",
                })),
            )
                .into_response();
        }
    };

    // The person who asked must still be allowed to ask (durable held
    // requests HR-2): approval can come much later, after a restart, and a
    // reviewer's yes never lends the requester authority they have lost.
    // Their roles are read fresh and the decision audited, as a durable run
    // checks its person before every run.
    if let Some((policy, path)) = held_entry_point(&state, &invocation.agent) {
        if policy.requires_auth()
            && authorize_stored_actor(&state, &record.requester_actor_id, &record.tenant_id, &policy, &path).is_err()
        {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "requester_lost_access",
                    "id": id,
                    "detail": "the person who made this request can no longer call it, so it does not run; deny the approval",
                })),
            )
                .into_response();
        }
    }

    // Re-run the held request under an approver that answers yes to the
    // one call the reviewer was shown, once, and to nothing else. Data
    // can have changed since the request was held, so the re-run can
    // reach its `approve` with other arguments, or reach another
    // `approve`; every one of them used to be answered yes.
    let shown = match state.approval_queue.arguments(&record.tenant_id, &id) {
        Ok(arguments) => arguments,
        Err(e) => {
            eprintln!("corvid serve: could not read what approval `{id}` was shown as: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": "approval_arguments_unreadable", "id": id }))).into_response();
        }
    };
    let granted = Arc::new(granted_approval::GrantedApprover::new(record.action.clone(), shown.clone()));

    // The served runtime with only its approver swapped, as each request
    // gets one: the connector mode, connector calls, model wiring, caller
    // tokens, tools and policies are all the ones serve started with. A
    // fresh runtime here dropped the connector mode and the model wiring,
    // so an approved request that reached a connector or a model failed.
    let bypass_runtime = state.runtime.with_approver(granted.clone());
    let reply = reply_encoding(&state, &invocation.agent);
    let outcome = run_ir_with_runtime(
        &state.ir,
        Some(&invocation.agent),
        invocation.args,
        &bypass_runtime,
    )
    .await;

    // The request asked for something the reviewer was not shown, or did
    // not reach what they approved. It is not recorded as approved, and
    // stays pending for a reviewer to deny; the person sends it again.
    if let Some(changed) = approval_no_longer_as_shown(&granted, &record.action, &shown) {
        state.held_requests.set_error(&id, &changed);
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": "approval_changed", "id": id, "detail": changed, "approval_status": "pending" })),
        )
            .into_response();
    }

    match outcome {
        // The request ran to its end without reaching the approved call:
        // what it does no longer needs approval. Its work is done, so it
        // must not stay held to be run again. Nothing was approved, and
        // the record says so: the approval is closed as not needed.
        Ok(value) if !granted.used() => {
            let actor = reviewer_context(&reviewer, &record);
            let reason = "not needed: the request ran without reaching the approved call";
            if let Err(e) = state.approval_queue.deny(&id, &record.tenant_id, &actor, Some(reason)) {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": "approval_transition_failed", "detail": e.to_string(), "handler_outcome": "succeeded" })),
                )
                    .into_response();
            }
            state.held_requests.remove(&id);
            activity_log::ran_after_approval(&state, &id, &invocation.agent, &Ok(value.clone()));
            (
                StatusCode::OK,
                Json(approved_results::kept(&state, &record, &invocation.agent, approved_answer(
                    &state,
                    &invocation.agent,
                    "not_needed",
                    Some(format!("the request ran without asking for `{}`, so nothing was approved", approvals_page::call_text(&record.action, &shown))),
                    reply.encode(&value, &reply.ty).unwrap_or_else(|reason| serde_json::json!({ "error": "unencodable_response", "detail": reason })),
                ))),
            )
                .into_response()
        }
        Ok(value) => {
            // Handler succeeded — NOW transition the queue and pop
            // the pending invocation. The 200 response carries the
            // re-executed agent's result. The transition records the
            // durable decision under the VERIFIED reviewer (52f-4b); the
            // queue's own tenant + self-approval checks run again as
            // defense in depth (the reviewer's role is set to the
            // approval's `required_role`, since the HTTP layer already
            // authorized via the `approvals.decide` permission).
            let actor = reviewer_context(&reviewer, &record);
            if let Err(e) = state.approval_queue.approve(
                &id,
                &record.tenant_id,
                &actor,
                Some("approved via /__approvals/:id/approve"),
            ) {
                // Queue transition failed AFTER successful handler
                // execution — the side effect already happened, so
                // we surface the queue error but the action is done.
                // Leave the pending invocation in place so the
                // operator can inspect/retry the queue transition if
                // needed. (This is a very rare edge case — SQLite
                // write failure mid-handler.)
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "error": "approval_transition_failed",
                        "detail": e.to_string(),
                        "handler_outcome": "succeeded",
                    })),
                )
                    .into_response();
            }
            state.held_requests.remove(&id);
            activity_log::reviewed(&state, &id, &reviewer.id, true);
            activity_log::ran_after_approval(&state, &id, &invocation.agent, &Ok(value.clone()));
            (
                StatusCode::OK,
                Json(approved_results::kept(&state, &record, &invocation.agent, approved_answer(
                    &state,
                    &invocation.agent,
                    "approved",
                    None,
                    reply.encode(&value, &reply.ty).unwrap_or_else(|reason| serde_json::json!({ "error": "unencodable_response", "detail": reason })),
                ))),
            )
                .into_response()
        }
        Err(err) => {
            // Handler errored — KEEP the approval pending, keep the
            // pending invocation, capture the error for diagnostic
            // surfacing via GET. The reviewer can /approve again to
            // retry (transient failure) or /deny to terminate
            // (permanent failure). Adversarial: a permanently-broken
            // handler creates a replayable approval but the reviewer
            // can /deny to exit; nothing here bypasses the original
            // approve boundary because retrying /approve still runs
            // the same one-call grant, local to this handler call.
            //
            // The 500 body and the `last_handler_error` a reviewer reads
            // over HTTP carry the public sentence, never the error's own
            // text, which may hold a URL or a path; the log has it all.
            let failure = public_failure(&err);
            log_failure("approved execution", &failure, &err.user_facing_detail());
            let detail = failure.detail.clone();
            state.held_requests.set_error(&id, &detail);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "approved_execution_failed",
                    "detail": detail,
                    "approval_status": "pending",
                    "retry": {
                        "possible": true,
                        "url": format!("/__approvals/{id}/approve"),
                        "note": "approval was not consumed; POST again to retry, or POST /__approvals/<id>/deny to terminate the pending invocation if the handler is permanently broken",
                    },
                })),
            )
                .into_response()
        }
    }
}

/// Why a re-run asked for something the reviewer did not approve, in
/// words for them; `None` when it asked for nothing else.
fn approval_no_longer_as_shown(
    granted: &granted_approval::GrantedApprover,
    action: &str,
    shown: &[serde_json::Value],
) -> Option<String> {
    use granted_approval::NotGranted;
    let approved = approvals_page::call_text(action, shown);
    let next = "Deny this approval and ask the person to send the request again";
    match granted.not_granted() {
        Some(NotGranted::Other { label, arguments }) => Some(format!(
            "the request did not run as shown: it was approved as `{approved}` and now asks for `{}`, which nobody was shown. {next}.",
            approvals_page::call_text(&label, &arguments)
        )),
        Some(NotGranted::Again) => {
            Some(format!("the request did not run as shown: it asked for `{approved}` a second time, and it was approved once. {next}."))
        }
        None => None,
    }
}

/// `POST /__approvals/:id/deny` — slice `serve-6`. Reviewer marks the
/// approval denied; the server transitions the queue record and
/// drops the pending invocation. No re-execution happens. 404 if
/// the approval doesn't exist, 409 if already decided.
/// 409 for a decision that arrives while another is being made on the
/// same approval. The caller reads the approval again to see how it ended.
fn decision_in_progress(id: &str) -> Response {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "decision_in_progress",
            "id": id,
            "detail": "another decision on this approval is being made now; read the approval again to see how it ended",
        })),
    )
        .into_response()
}

async fn deny_approval(
    State(state): State<Arc<ServeState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let checked = browser_form::with_form_csrf(&headers, &body);
    let answer = deny_decision(state, id, checked).await;
    if browser_form::wants_page(&headers) {
        return approvals_page::decision_page(answer, "Denied").await;
    }
    answer
}

async fn deny_decision(state: Arc<ServeState>, id: String, headers: axum::http::HeaderMap) -> Response {
    // Slice 52f-4b: same reviewer enforcement as approve — 404/409/401/403.
    let (reviewer, record) =
        match enforce_approval_reviewer(&state, &id, HttpMethod::Post, &headers) {
            Ok(pair) => pair,
            Err(resp) => return resp,
        };

    // One decision at a time: the held request must run for one approval
    // only, and a denial must not land while an approval is running it.
    let Some(_claim) = state.decision_claims.claim(&id) else {
        return decision_in_progress(&id);
    };

    let actor = reviewer_context(&reviewer, &record);
    if let Err(e) = state.approval_queue.deny(
        &id,
        &record.tenant_id,
        &actor,
        Some("denied via /__approvals/:id/deny"),
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": "approval_transition_failed",
                "detail": e.to_string(),
            })),
        )
            .into_response();
    }

    // Drop the pending invocation; it will never re-execute.
    state.held_requests.remove(&id);
    activity_log::reviewed(&state, &id, &reviewer.id, false);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "denied",
            "id": id,
        })),
    )
        .into_response()
}

/// The queue-transition actor context for a VERIFIED reviewer (slice
/// 52f-4b). The real authority — the `approvals.decide` permission — was
/// already checked at the HTTP layer by `enforce_approval_reviewer`; the
/// queue's own tenant + self-approval checks run again as defense in
/// depth on the reviewer's real id + tenant, and its `required_role`
/// check is satisfied by construction (there is no anonymous reviewer and
/// no magic role gate).
/// Refuse an approval the queue would refuse to record, before its held
/// request runs: `410 approval_expired` (and the approval is marked
/// expired) past its expiry, `403 approval_refused` for any other rule the
/// queue holds, such as a delegation to someone else.
fn refuse_before_running(
    state: &ServeState,
    id: &str,
    reviewer: &corvid_runtime::AuthActor,
    record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
) -> Option<Response> {
    let now = corvid_runtime::tracing::now_ms();
    let actor = reviewer_context(reviewer, record);
    if now >= record.expires_ms {
        let _ = state.approval_queue.expire(id, &record.tenant_id, &actor.actor_id, Some("expired before approval"), now);
        // An expired approval never runs, so its held request is dropped.
        state.held_requests.remove(id);
        return Some(
            (
                StatusCode::GONE,
                Json(serde_json::json!({
                    "error": "approval_expired",
                    "id": id,
                    "detail": "the approval expired before it was approved, so its request did not run; send the request again for a new approval",
                })),
            )
                .into_response(),
        );
    }
    let refused = corvid_runtime::authorize_approval_transition(
        record,
        &actor,
        corvid_runtime::ApprovalTransitionKind::Approve,
        now,
    )
    .err()?;
    Some(
        (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "approval_refused", "id": id, "detail": refused.to_string() })),
        )
            .into_response(),
    )
}

fn reviewer_context(
    reviewer: &corvid_runtime::AuthActor,
    record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
) -> ApprovalActorContext {
    // `enforce_approval_reviewer` has just proved the actor actually
    // holds this exact source-declared role. This is evidence carried
    // into the queue transition, not a fabricated grant.
    ApprovalActorContext {
        actor_id: reviewer.id.clone(),
        tenant_id: reviewer.tenant_id.clone(),
        role: record.required_role.clone(),
    }
}

/// `GET /__approvals/<id>` — fetch one queued approval.
async fn get_approval(
    State(state): State<Arc<ServeState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
) -> Response {
    // A reviewer reads the whole record; the person who made the request
    // reads the state of their own (`approval_reader`).
    let actor = match approval_reader::approval_reader(&state, &id, &headers) {
        Ok(approval_reader::ApprovalReader::Reviewer(actor)) => actor,
        Ok(approval_reader::ApprovalReader::Requester(view)) => return (StatusCode::OK, Json(view)).into_response(),
        Err(response) => return response,
    };
    let found = state.approval_queue.get(&id).and_then(|record| match record {
        Some(record) if record.tenant_id == actor.tenant_id => {
            let arguments = state.approval_queue.arguments(&record.tenant_id, &record.id)?;
            Ok(Some((record, arguments)))
        }
        _ => Ok(None),
    });
    match found {
        Ok(Some((record, arguments))) => {
            // 33Q2 — surface the captured `last_handler_error` (if any)
            // from the held request so a reviewer probing why an
            // approval is still `pending` after they POSTed /approve
            // can see "the handler errored with <message>; you may
            // retry or deny" instead of guessing.
            let last_handler_error = state.held_requests.last_error(&id);
            let mut body = serde_json::json!({
                "id": record.id,
                "action": record.action,
                "arguments": arguments,
                "status": record.status,
                "tenant_id": record.tenant_id,
                "requester_actor_id": record.requester_actor_id,
                "created_ms": record.created_ms,
                "updated_ms": record.updated_ms,
            });
            if let Some(err) = last_handler_error {
                body["last_handler_error"] = serde_json::json!(err);
                body["retry_possible"] = serde_json::json!(true);
            }
            // A reviewer was sent the result when they approved; it is
            // here when they come back to the request.
            approved_results::add_to(&mut body, &state, &record, approved_results::Reader::Reviewer);
            (StatusCode::OK, Json(body)).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "approval_not_found", "id": id })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": "approval_queue_get_failed",
                "detail": e.to_string(),
            })),
        )
            .into_response(),
    }
}

fn bad_request(error: &str, detail: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": error, "detail": detail })),
    )
        .into_response()
}

/// 400 for a JSON body that does not match the route's declared type.
/// `path`, `expected` and `found` locate the problem for the client.
/// Decode part of a request and hold it to the calc rules of its type
/// (calc refinements): the one step, so no request value is decoded with
/// its rules left unchecked. A decode error is `decode`'s own. A value a
/// rule refuses is `400` under `error`, naming the field, with the
/// rule's message for people.
fn holding_rules<E>(
    state: &ServeState,
    error: &str,
    decode: impl FnOnce() -> Result<Value, E>,
) -> Result<Result<Value, E>, Response> {
    corvid_vm::decode_holding_rules(&state.ir, &state.runtime, decode).map_err(|refused| {
        // What was refused, without the error's place in the source: a
        // value from a request has none, and "[0..0]" in front of the
        // author's message means nothing to the person who sent it.
        let said = refused.kind.to_string();
        let mut body = serde_json::json!({ "error": error, "detail": said });
        if let corvid_vm::InterpErrorKind::RuleRefused { slot, rule, message, .. } = &refused.kind {
            body["field"] = serde_json::json!(slot);
            body["rule"] = serde_json::json!(rule);
            if let Some(message) = message {
                body["message"] = serde_json::json!(message);
            }
            return (StatusCode::BAD_REQUEST, Json(body)).into_response();
        }
        // A rule that could not be run is the server's failure, not the caller's.
        (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": "rule_not_checked", "detail": said }))).into_response()
    })
}

fn invalid_body(error: &JsonDecodeError) -> Response {
    let mut body = error.to_json();
    body["error"] = serde_json::json!("invalid_body");
    body["detail"] = serde_json::json!(error.message());
    (StatusCode::BAD_REQUEST, Json(body)).into_response()
}

fn internal_error(error: &str, detail: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": error, "detail": detail })),
    )
        .into_response()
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

fn method_filter(m: HttpMethod) -> MethodFilter {
    match m {
        HttpMethod::Get => MethodFilter::GET,
        HttpMethod::Post => MethodFilter::POST,
        HttpMethod::Put => MethodFilter::PUT,
        HttpMethod::Patch => MethodFilter::PATCH,
        HttpMethod::Delete => MethodFilter::DELETE,
        // The checker refuses `HEAD` and `OPTIONS` routes; the mapping is
        // still exact rather than a guess.
        HttpMethod::Head => MethodFilter::HEAD,
        HttpMethod::Options => MethodFilter::OPTIONS,
    }
}


/// 33Q9 helper — return true when executing `agent_name` can reach an
/// `IrStmt::Approve`, following agent calls transitively. Used by the
/// serve startup banner to label routes as approval-gated vs not.
///
/// Slice 52a made every route dispatch through a synthetic handler
/// agent whose body is `return <handler>(...)`, so the `approve`
/// boundary usually lives one call deeper than the handler agent
/// itself — the detection must follow agent calls or it under-reports
/// every real route. A `visited` set bounds recursion through cycles.
/// Exotic expression forms (stream combinators, replay) fall through
/// to `false`: a conservative under-count with no false positives,
/// matching the label's original contract.
fn agent_body_contains_approve(ir: &IrFile, agent_name: &str) -> bool {
    let mut visited = std::collections::HashSet::new();
    agent_reaches_approve(ir, agent_name, &mut visited)
}

fn agent_reaches_approve(
    ir: &IrFile,
    agent_name: &str,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    if !visited.insert(agent_name.to_string()) {
        return false;
    }
    match ir.agents.iter().find(|a| a.name == agent_name) {
        Some(agent) => block_reaches_approve(ir, &agent.body, visited),
        None => false,
    }
}

fn block_reaches_approve(
    ir: &IrFile,
    block: &corvid_ir::IrBlock,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    block
        .stmts
        .iter()
        .any(|s| stmt_reaches_approve(ir, s, visited))
}

fn stmt_reaches_approve(
    ir: &IrFile,
    stmt: &IrStmt,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    match stmt {
        IrStmt::Approve { .. } => true,
        IrStmt::Let { value, .. }
        | IrStmt::Yield { value, .. }
        | IrStmt::Destructure { value, .. }
        | IrStmt::Assign { value, .. } => expr_reaches_approve(ir, value, visited),
        IrStmt::Expr { expr, .. } => expr_reaches_approve(ir, expr, visited),
        IrStmt::Return { value, .. } => {
            value.as_ref().is_some_and(|e| expr_reaches_approve(ir, e, visited))
        }
        IrStmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            expr_reaches_approve(ir, cond, visited)
                || block_reaches_approve(ir, then_block, visited)
                || else_block
                    .as_ref()
                    .is_some_and(|b| block_reaches_approve(ir, b, visited))
        }
        IrStmt::For { iter, body, .. } => {
            expr_reaches_approve(ir, iter, visited) || block_reaches_approve(ir, body, visited)
        }
        IrStmt::While { cond, body, .. } => {
            expr_reaches_approve(ir, cond, visited) || block_reaches_approve(ir, body, visited)
        }
        IrStmt::Atomic { body, .. } => block_reaches_approve(ir, body, visited),
        IrStmt::Parallel { arms, .. } => arms
            .iter()
            .any(|arm| expr_reaches_approve(ir, &arm.call, visited)),
        IrStmt::Break { .. }
        | IrStmt::Continue { .. }
        | IrStmt::Pass { .. }
        | IrStmt::Dup { .. }
        | IrStmt::Drop { .. } => false,
    }
}

fn expr_reaches_approve(
    ir: &IrFile,
    expr: &corvid_ir::IrExpr,
    visited: &mut std::collections::HashSet<String>,
) -> bool {
    use corvid_ir::{IrCallKind, IrExprKind};
    match &expr.kind {
        IrExprKind::Call {
            kind: IrCallKind::Agent { .. },
            callee_name,
            args,
        } => {
            agent_reaches_approve(ir, callee_name, visited)
                || args.iter().any(|a| expr_reaches_approve(ir, a, visited))
        }
        IrExprKind::Call { args, .. } => {
            args.iter().any(|a| expr_reaches_approve(ir, a, visited))
        }
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            expr_reaches_approve(ir, receiver, visited)
                || args.iter().any(|a| expr_reaches_approve(ir, a, visited))
        }
        IrExprKind::FieldAccess { target, .. } => expr_reaches_approve(ir, target, visited),
        IrExprKind::Index { target, index } => {
            expr_reaches_approve(ir, target, visited) || expr_reaches_approve(ir, index, visited)
        }
        IrExprKind::BinOp { left, right, .. } | IrExprKind::WrappingBinOp { left, right, .. } => {
            expr_reaches_approve(ir, left, visited) || expr_reaches_approve(ir, right, visited)
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
            expr_reaches_approve(ir, operand, visited)
        }
        IrExprKind::Match { scrutinee, arms } => {
            expr_reaches_approve(ir, scrutinee, visited)
                || arms.iter().any(|arm| {
                    arm.guard
                        .as_ref()
                        .is_some_and(|g| expr_reaches_approve(ir, g, visited))
                        || expr_reaches_approve(ir, &arm.body, visited)
                })
        }
        IrExprKind::StructLiteral { fields, spread, .. } => {
            fields
                .iter()
                .any(|(_, e)| expr_reaches_approve(ir, e, visited))
                || spread
                    .as_ref()
                    .is_some_and(|s| expr_reaches_approve(ir, s, visited))
        }
        IrExprKind::Lambda { body, .. } => expr_reaches_approve(ir, body, visited),
        IrExprKind::MapLiteral { keys, values } => {
            keys.iter().chain(values.iter()).any(|e| expr_reaches_approve(ir, e, visited))
        }
        IrExprKind::List { items } => {
            items.iter().any(|e| expr_reaches_approve(ir, e, visited))
        }
        IrExprKind::UnwrapGrounded { value } => expr_reaches_approve(ir, value, visited),
        IrExprKind::ResultOk { inner }
        | IrExprKind::ResultErr { inner }
        | IrExprKind::OptionSome { inner }
        | IrExprKind::TryPropagate { inner }
        | IrExprKind::TrustBoundary { inner } => expr_reaches_approve(ir, inner, visited),
        IrExprKind::Ask { prompt, .. } => expr_reaches_approve(ir, prompt, visited),
        IrExprKind::Choose { options } => expr_reaches_approve(ir, options, visited),
        IrExprKind::TryRetry { body, fallback, .. } => {
            expr_reaches_approve(ir, body, visited)
                || fallback
                    .as_ref()
                    .is_some_and(|f| expr_reaches_approve(ir, f, visited))
        }
        // Literals, locals, decls, option-none, weak/stream combinators,
        // and replay fall through: no agent call reachable through them
        // in a route handler (conservative under-count, no false positive).
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request_text::urldecode;
    use corvid_ast::Span;
    use corvid_ir::IrField;

    #[test]
    fn axum_path_translates_single_brace_param() {
        assert_eq!(corvid_route_to_axum_path("/orders/{id}"), "/orders/:id");
    }

    #[test]
    fn axum_path_translates_multiple_params() {
        assert_eq!(
            corvid_route_to_axum_path("/tenants/{tenant}/orders/{id}"),
            "/tenants/:tenant/orders/:id"
        );
    }

    #[test]
    fn axum_path_leaves_static_paths_untouched() {
        assert_eq!(corvid_route_to_axum_path("/health"), "/health");
    }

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
        assert!(coerce_str_to_value("notanint", &Type::Int, &types).is_err());
        assert!(coerce_str_to_value("19.9.0", &Type::Decimal, &types).is_err());
        // Was passed on as a String where a list was declared.
        let error = coerce_str_to_value("1,2", &Type::List(Box::new(Type::Int)), &types).unwrap_err();
        assert!(error.contains("cannot be read from request text"), "{error}");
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
                    json_key: None,
                    span: Span::new(0, 0),
                },
                IrField {
                    name: "q".into(),
                    ty: Type::String,
                    refinement: None,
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
            urlencoded_record("limit=10&q=widgets", &Type::Struct(DefId(9)), &types_by_id, "query")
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
                json_key: None,
                span: Span::new(0, 0),
            }],
            variants: vec![],
            span: Span::new(0, 0),
        };
        let mut types_by_id: HashMap<DefId, &IrType> = HashMap::new();
        types_by_id.insert(DefId(9), &ty);
        assert!(urlencoded_record("", &Type::Struct(DefId(9)), &types_by_id, "query").is_err());
    }
}

/// The `requires` policy and path of the route or action whose handler is
/// `agent`, for re-checking a held request's requester at approve time.
fn held_entry_point(state: &ServeState, agent: &str) -> Option<(corvid_ir::IrRoutePolicy, String)> {
    let ir = &state.ir;
    if let Some(defined) = ir.agents.iter().find(|candidate| candidate.name == agent) {
        if let Some(action) = ir.actions.iter().find(|action| action.agent == defined.id) {
            return Some((action.policy.clone(), format!("{}{}", corvid_types::action_input::ACTIONS_PATH, action.name)));
        }
    }
    ir.servers
        .iter()
        .flat_map(|server| server.routes.iter())
        .find(|route| route.handler_agent == agent)
        .and_then(|route| route.policy.clone().map(|policy| (policy, route.path.clone())))
}

/// Whether any route or action of `ir` can hold a request for approval.
fn approval_gated(ir: &IrFile) -> bool {
    ir.actions.iter().any(|action| action.approval.is_some())
        || ir.servers.iter().flat_map(|server| server.routes.iter()).any(|route| route.approval_policy.is_some())
}
