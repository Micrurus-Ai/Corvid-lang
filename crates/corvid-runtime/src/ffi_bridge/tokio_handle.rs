//! Tokio runtime construction + handle borrow, plus the
//! `Runtime` builders both `corvid_runtime_init` variants drive.
//!
//! `build_tokio_runtime` produces the multi-thread tokio runtime
//! the bridge stores behind `BridgeState`. `build_corvid_runtime`
//! is the live-adapter init that picks providers from
//! `ANTHROPIC_API_KEY` / `OPENAI_API_KEY` / `GEMINI_API_KEY` /
//! `OLLAMA_*` env vars; `build_embedded_corvid_runtime` is the
//! deny-everything cdylib variant. `tokio_handle()` is the `pub
//! fn` `#[tool]` wrappers and the Cranelift codegen call to
//! reach into the active tokio runtime.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::path::PathBuf;
use std::sync::Arc;

use crate::approvals::{ProgrammaticApprover, StdinApprover};
use crate::runtime::{Runtime, RuntimeBuilder};
use crate::tracing::{fresh_run_id, Tracer};
use corvid_trace_schema::WRITER_NATIVE;

use super::state::bridge;
use crate::trace_switch::Recording;

/// Tokio handle the `#[tool]` wrappers block_on. Panics if
/// `corvid_runtime_init` hasn't run — matches the eager-init contract.
pub fn tokio_handle() -> tokio::runtime::Handle {
    bridge().tokio_handle()
}
pub(super) fn build_tokio_runtime() -> tokio::runtime::Runtime {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    builder.enable_all();
    // A task the runtime starts on its own threads has the stack a wait
    // has (`work_stack`), not the two megabytes tokio would choose.
    #[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
    builder.thread_stack_size(super::work_stack::WORK_STACK_BYTES);
    if let Ok(n) = std::env::var("CORVID_TOKIO_WORKERS") {
        if let Ok(parsed) = n.parse::<usize>() {
            if parsed > 0 {
                builder.worker_threads(parsed);
            }
        }
    }
    builder
        .build()
        .expect("construct multi-thread tokio runtime")
}

/// The MCP servers the configuration a built program carries declares
/// (`[mcp.servers]` in the file `CORVID_CONFIG` names, or the `corvid.toml`
/// beside the executable), read as `corvid run` reads them. No file means
/// no servers; one that cannot be read stops the program, by name.
fn carried_mcp_servers() -> Result<std::collections::HashMap<String, crate::mcp::McpServerConfig>, String> {
    let Some(config) = crate::llm::answer_source::carried_config().filter(|path| path.is_file()) else {
        return Ok(Default::default());
    };
    let declared = corvid_types::CorvidConfig::load_from_path(&config)
        .map_err(|error| format!("corvid: `{}` cannot be read: {error}", config.display()))?;
    Ok(declared.map(|config| crate::mcp::servers_from_config(&config.mcp)).unwrap_or_default())
}

/// The `[io] root` the configuration a built program carries declares,
/// anchored at that file's folder, or `CORVID_IO_ROOT`, by the rule
/// `corvid run` follows (`IoToolPolicy::from_environment_or_config`). No
/// file and no variable means every file call fails closed; a file that
/// cannot be read stops the program, by name.
fn carried_io_policy(config: Option<PathBuf>) -> Result<crate::io::IoToolPolicy, String> {
    let Some(config) = config.filter(|path| path.is_file()) else {
        return Ok(crate::io::IoToolPolicy::from_environment_or_config(None));
    };
    let declared = corvid_types::CorvidConfig::load_from_path(&config)
        .map_err(|error| format!("corvid: `{}` cannot be read: {error}", config.display()))?;
    let root = declared.as_ref().and_then(|declared| declared.io.root.as_deref());
    Ok(crate::io::IoToolPolicy::from_environment_or_config(Some((config.as_path(), root))))
}

/// The certificate authorities `[http] trust` names in the configuration
/// `config`, read from that file's directory, as `corvid run` reads them
/// from the project's. No configuration means the built-in roots only; a
/// named file that cannot be used stops the program, by name.
pub(super) fn carried_http_trust(config: Option<PathBuf>) -> Result<crate::http_trust::HttpTrust, String> {
    match config {
        Some(config) => crate::http_trust::HttpTrust::from_config_file(&config).map_err(|refusal| format!("corvid: {refusal}")),
        None => Ok(crate::http_trust::HttpTrust::built_in_only()),
    }
}

/// The runtime a native executable runs on, or the configuration it
/// refuses, as the line the binary prints before it stops.
pub(super) fn build_corvid_runtime() -> Result<Runtime, String> {
    // The test switches the build honours, from its mark: a plain build
    // started with one set stops here and names it.
    let switches = super::build_mark::honoured()?;
    // The settings beside it are the ones it was built with, or named by
    // the operator, before anything reads them.
    super::build_mark::settings_refusal()?;
    // The models the program imports, opened beside the binary before it
    // runs (a library calls no model yet); a missing or changed file stops it here (NL-2b).
    super::model_exports::open_registered_models();
    // Read first: the trace exporter reaches its collector trusting it too.
    let trust = carried_http_trust(crate::llm::answer_source::carried_config())?;
    let mut b: RuntimeBuilder = Runtime::builder()
        .tracer(build_tracer_from_env_or_default(&trust)?)
        .trace_source(trace_source())
        .trace_schema_writer(WRITER_NATIVE);
    // A native executable's configuration is the `corvid.toml` beside it
    // (or the file `CORVID_CONFIG` names), never one near the directory it
    // happens to be started in (config location CL-1).
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)) {
        b = b.model_catalog_file(dir.join("corvid.toml"));
    }
    b = b.mcp_servers(carried_mcp_servers()?);
    b = b.http_trust(trust);
    b = b.io_policy(carried_io_policy(crate::llm::answer_source::carried_config())?);

    // Approver: the terminal by default; yes to every approval when a
    // build for tests honours `CORVID_APPROVE_AUTO`. A served request
    // decides by its route's approver instead, as `corvid serve` does
    // (`approval_exports::RunApprover`).
    let own: Arc<dyn crate::approvals::Approver> = if switches.approves_all() {
        Arc::new(ProgrammaticApprover::always_yes())
    } else {
        Arc::new(StdinApprover::new())
    };
    b = b.approver(Arc::new(super::approval_exports::RunApprover(own)));

    if let Ok(seed) = std::env::var("CORVID_ROLLOUT_SEED") {
        if let Ok(parsed) = seed.parse::<u64>() {
            b = b.rollout_seed(parsed);
        }
    }
    if let Some(path) = std::env::var_os(crate::trace_directory::REPLAY_ENV) {
        if let (Some(step), Some(replacement)) = (
            std::env::var_os("CORVID_REPLAY_MUTATE_STEP"),
            std::env::var_os("CORVID_REPLAY_MUTATE_JSON"),
        ) {
            let step = step
                .to_string_lossy()
                .parse::<usize>()
                .expect("CORVID_REPLAY_MUTATE_STEP must be a positive integer");
            let replacement: serde_json::Value = serde_json::from_str(&replacement.to_string_lossy())
                .expect("CORVID_REPLAY_MUTATE_JSON must contain valid JSON");
            b = b.mutation_replay_from(PathBuf::from(path), step, replacement);
        } else if let Some(model) = std::env::var_os("CORVID_REPLAY_MODEL") {
            b = b.differential_replay_from(PathBuf::from(path), model.to_string_lossy().into_owned());
        } else {
            b = b.replay_from(PathBuf::from(path));
        }
    }

    // Register every supported LLM adapter unconditionally
    // so the model-prefix dispatch in `LlmRegistry::call` can route
    // any `CORVID_MODEL` to its provider. Adapters that need an API
    // key fall back to an empty string when the env var is missing —
    // calls then surface as `HTTP 401` from the provider, which is
    // a clearer failure than silently routing nowhere.
    //
    // Test-mode env-var mock takes PRECEDENCE: when
    // `CORVID_TEST_MOCK_LLM=1`, the mock handles every model spec
    // (its `handles` returns true unconditionally), avoiding real
    // API calls in CI even when keys leak into the env.
    // The models, through the one wiring the interpreter takes too: the
    // test stand-in, the recorded answers its project chose (or `corvid
    // run` hands over), `CORVID_MODEL`, then every provider.
    let recorded = crate::llm::answer_source::recorded_answers_for_built_program().map_err(|reason| format!("corvid: {reason}"))?;
    b = crate::llm::providers::with_model_wiring(b, recorded, &switches);

    // The tool stand-ins the build honours, through the one registration
    // the interpreter takes too.
    b = b.tool_stand_ins(&switches);

    b = install_connectors(b)?;
    b = install_python_calls(b);
    let runtime = check_python(with_model_declarations(refuse_unread_catalog(b.build())?))?;
    // The local embedding models the program imports (NL-3b).
    super::model_exports::register_opened_embedders(&runtime);
    // The program's own tools, from the library a worker names (worker
    // tools WT-2): a job runner reaches them by name at run time.
    if let Some(path) = std::env::var_os("CORVID_TOOLS_CDYLIB").filter(|path| !path.is_empty()) {
        crate::catalog_c_api::open_tools_library(std::path::Path::new(&path)).map_err(|error| format!("corvid: {error}"))?;
    }
    super::durable_job::bound_to_durable_job(runtime)
}


/// A model catalog that could not be read is refused, naming it, instead
/// of pricing calls as if it were absent (config location CL-1). A binary
/// refuses to start; a library refuses each call (LF-2b).
fn refuse_unread_catalog(runtime: Runtime) -> Result<Runtime, String> {
    match runtime.model_catalog_error() {
        Some(error) => Err(format!("error: {error}")),
        None => Ok(runtime),
    }
}

/// The connector specs the compiled program embeds, installed by its
/// `main` through [`corvid_register_connectors`] before the runtime is
/// built.
static REGISTERED_CONNECTORS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Install the connector specs a native program embeds. Called by the generated `main` before `corvid_runtime_init`.
///
/// # Safety
/// `specs` must be a live Corvid string holding the JSON the compiler
/// wrote with `connectors::connector_calls_json`.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_connectors(specs: crate::abi::CorvidString) {
    // SAFETY: the caller promises `specs` is a live Corvid string.
    let text = unsafe { specs.as_str() }.to_string();
    let _ = REGISTERED_CONNECTORS.set(text);
}

/// The Python calls the compiled program embeds, the root file a refusal
/// names, and when this program checks its Python.
static REGISTERED_PYTHON_CALLS: std::sync::OnceLock<(String, String, PythonCheck)> = std::sync::OnceLock::new();

/// When a compiled program checks that this machine has what its Python
/// calls need, and what a missing module does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PythonCheck {
    /// Only when its server asks: a route runner.
    WhenAsked,
    /// As its runtime starts, and it refuses to start without them.
    Refuses,
    /// As its calls are installed, and it warns: a program that starts no
    /// runtime and so calls no Python. It ran without a check before, so it
    /// is warned until a release on or after 2027-06-30 refuses it, as the
    /// interpreter does today.
    Warns,
}

/// Install the Python calls a native program embeds, before its runtime
/// is built. A built program and a job runner check at start that this
/// machine has what the calls need; a route runner runs once per request,
/// and its server asks it once at start instead ([`PYTHON_CHECK_ENV`]).
/// `check_at_start` is 0 for that runner, 2 for a program that starts no
/// runtime ([`PythonCheck::Warns`]), and 1 for every other program.
///
/// # Safety
/// `specs` and `program` must be live Corvid strings: `specs` the JSON the
/// compiler wrote with `python_calls::python_calls_json`.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_python_calls(specs: crate::abi::CorvidString, program: crate::abi::CorvidString, check_at_start: i64) {
    // SAFETY: the caller promises `specs` is a live Corvid string.
    let text = unsafe { specs.as_str() }.to_string();
    // SAFETY: the caller promises `program` is a live Corvid string.
    let program = unsafe { program.as_str() }.to_string();
    let check = match check_at_start {
        0 => PythonCheck::WhenAsked,
        2 => PythonCheck::Warns,
        _ => PythonCheck::Refuses,
    };
    if REGISTERED_PYTHON_CALLS.set((text, program, check)).is_ok() && check == PythonCheck::Warns {
        warn_of_missing_python();
    }
}

/// The check of a program that starts no runtime: what is missing is said
/// on the error stream, and the program runs. A replay needs no Python, so
/// it is not looked for. Asked for the check alone
/// ([`PYTHON_CHECK_ENV`]), the program ends after it.
fn warn_of_missing_python() {
    let Some((text, program, _)) = REGISTERED_PYTHON_CALLS.get() else { return };
    if std::env::var_os(crate::trace_directory::REPLAY_ENV).is_none() {
        let config = crate::llm::answer_source::carried_config();
        let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf));
        let library = crate::python_library::declared_in(config.as_deref(), beside.as_deref());
        let calls = embedded_python_calls(text);
        if let Err(problem) = crate::python_library::hand_over(&library).and_then(|()| crate::python_calls::start_check(&calls)) {
            let problem = problem.to_string();
            let problem = problem.trim_end_matches('.');
            say!(
                "warning: {program} imports Python that is not ready on this machine: {problem}. Nothing this program runs \
                 calls that Python, so it runs. A release on or after 2027-06-30 will refuse to start it: make the Python \
                 ready, or remove the import."
            );
        }
    }
    if std::env::var(PYTHON_CHECK_ENV).as_deref() == Ok("1") {
        super::process_end::end_process(0);
    }
}

/// A built server sets it to `1` to ask its route runner, once at start,
/// whether this machine has what the program's Python calls need.
pub const PYTHON_CHECK_ENV: &str = "CORVID_PYTHON_CHECK";

/// The Python calls embedded as `text`. Each project file is found beside
/// the binary, or beside a library's own file, where the build placed it.
fn embedded_python_calls(text: &str) -> crate::python_calls::PythonCalls {
    let beside = match crate::library_folder::library_folder() {
        Some(folder) => folder.to_path_buf(),
        None => std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)).unwrap_or_default(),
    };
    crate::python_calls::python_calls_from_json(text, &beside).unwrap_or_else(|reason| panic!("internal compiler error: {reason}"))
}

/// Install the embedded Python calls on `b`.
fn install_python_calls(b: crate::runtime::RuntimeBuilder) -> crate::runtime::RuntimeBuilder {
    let Some((text, _, _)) = REGISTERED_PYTHON_CALLS.get() else { return b };
    b.python_calls(embedded_python_calls(text))
}

/// Check, once the runtime is built, that this machine has what the
/// program's Python calls need, when this program checks at start or its
/// server asked: refused in `corvid run`'s words, naming the program.
fn check_python(runtime: Runtime) -> Result<Runtime, String> {
    let Some((_, program, check)) = REGISTERED_PYTHON_CALLS.get() else { return Ok(runtime) };
    // The runner a server keeps to hold Python checks as it starts, so a
    // server whose machine lacks what the calls need refuses to start.
    let asked = std::env::var(PYTHON_CHECK_ENV).as_deref() == Ok("1") || std::env::var(crate::python_host::HOST_ENV).as_deref() == Ok("serve");
    if *check == PythonCheck::Warns || (*check == PythonCheck::WhenAsked && !asked) {
        return Ok(runtime);
    }
    let found = runtime.check_python_at_start();
    // The check is the whole of this process, so it leaves no trace of a
    // run. The runtime is not started yet, and the process's end, which
    // removes such a trace, would not find it.
    if asked && (*check == PythonCheck::Refuses || found.is_err()) {
        super::state::leave_no_trace_of(&runtime);
    }
    match found {
        // Asked of a built program or a job runner, the check is the whole
        // run, as it is for a route runner (which ends in its route
        // selection): `corvid build` asks it of a program it placed a
        // bundled Python beside.
        Ok(()) if asked && *check == PythonCheck::Refuses => super::process_end::end_process(0),
        Ok(()) => Ok(runtime),
        Err(problem) => Err(format!("error: {program} cannot start: {problem}")),
    }
}

/// The model declarations the compiled program embeds (model prices MP-1),
/// installed by its `main`, or a library's first call, through
/// [`corvid_register_models`] before the runtime is built.
static REGISTERED_MODELS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Install the model declarations a native program embeds, so a declared
/// model reaches its provider and its declared price prices its calls, as on
/// the interpreter. The first call wins: a library makes it before each
/// call's runtime start, and only the first one counts.
///
/// # Safety
/// `declarations` must be a live Corvid string holding the JSON the compiler
/// wrote with `model_declarations::model_declarations_json`.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_models(declarations: crate::abi::CorvidString) {
    if REGISTERED_MODELS.get().is_some() {
        return;
    }
    // SAFETY: the caller promises `declarations` is a live Corvid string.
    let text = unsafe { declarations.as_str() }.to_string();
    let _ = REGISTERED_MODELS.set(text);
}

/// Start the embedded model declarations on a runtime just built.
fn with_model_declarations(runtime: Runtime) -> Runtime {
    if let Some(text) = REGISTERED_MODELS.get() {
        let declarations = crate::model_declarations::model_declarations_from_json(text)
            .unwrap_or_else(|reason| panic!("internal compiler error: {reason}"));
        for declaration in &declarations {
            runtime.register_model_declaration(declaration);
        }
    }
    runtime
}

/// Install the embedded connectors on `b`, with the mode and HTTP policy
/// the environment names. A program with connectors refuses to start
/// without a mode, and in `real` mode without an `[http] allow` list,
/// as the interpreter does: neither is ever picked for the program.
fn install_connectors(mut b: crate::runtime::RuntimeBuilder) -> Result<crate::runtime::RuntimeBuilder, String> {
    let Some(text) = REGISTERED_CONNECTORS.get() else { return Ok(b) };
    let specs = crate::connectors::connector_calls_from_json(text).unwrap_or_else(|reason| {
        panic!("internal compiler error: {reason}")
    });
    let mode = match std::env::var("CORVID_CONNECTOR_MODE") {
        Ok(name) => corvid_ast::ConnectorMode::from_name(name.trim()).ok_or_else(|| {
            format!("corvid: CORVID_CONNECTOR_MODE is `{name}`; it is one of `mock`, `replay` or `real`")
        })?,
        Err(_) => {
            return Err(
                "corvid: this program calls connectors, so it needs a mode: set CORVID_CONNECTOR_MODE to `real` or `replay` (there is no default)"
                    .to_string(),
            )
        }
    };
    if mode == corvid_ast::ConnectorMode::Mock {
        return Err("corvid: mock mode evaluates Corvid mock payloads; run this program with `corvid run --mode mock` on the interpreter".to_string());
    }
    let policy = std::env::var("CORVID_HTTP_ALLOW")
        .ok()
        .and_then(|text| crate::http::HttpEgressPolicy::from_allow_list(&text));
    match policy {
        Some(policy) => b = b.http_policy(policy),
        None if mode == corvid_ast::ConnectorMode::Real => {
            return Err(
                "corvid: this program calls connectors in `real` mode, so it needs the hosts it may reach: set CORVID_HTTP_ALLOW to a comma-separated host list"
                    .to_string(),
            )
        }
        None => {}
    }
    Ok(b.connector_mode(Some(mode)).connector_calls(specs))
}

/// The runtime a library's calls run on, or the configuration it refuses,
/// which each call then returns to the host (LF-2b).
pub(super) fn build_embedded_corvid_runtime() -> Result<Runtime, String> {
    // The test switches the library honours, from its mark: a plain
    // library refuses each call while one is set, naming it.
    let switches = super::build_mark::honoured()?;
    // A library that calls Python finds its files, its configuration and the
    // plugin beside its own file, never beside its host's executable.
    if REGISTERED_PYTHON_CALLS.get().is_some() {
        let library = crate::catalog_c_api::current_library_path()
            .map_err(|error| format!("corvid: the library's Python files cannot be found: {error}"))?;
        crate::library_folder::runs_in_library(library.parent().map(std::path::Path::to_path_buf).unwrap_or_default());
    }
    // The model files the library imports, opened beside it (NL-5).
    super::model_exports::open_library_models()?;
    // A library reads only the configuration its host names (CL-1). Read
    // first: the trace exporter reaches its collector trusting it too.
    let trust = carried_http_trust(crate::llm::answer_source::named_config())?;
    let mut b = Runtime::builder()
        .tracer(build_tracer_from_env_or_default(&trust)?)
        .trace_schema_writer(WRITER_NATIVE)
        .approver(Arc::new(ProgrammaticApprover::new(|req| {
            crate::catalog_c_api::decide_registered_approval(req)
        })));
    b = b.http_trust(trust);

    if let Ok(seed) = std::env::var("CORVID_ROLLOUT_SEED") {
        if let Ok(parsed) = seed.parse::<u64>() {
            b = b.rollout_seed(parsed);
        }
    }
    if let Some(path) = std::env::var_os(crate::trace_directory::REPLAY_ENV) {
        if let (Some(step), Some(replacement)) = (
            std::env::var_os("CORVID_REPLAY_MUTATE_STEP"),
            std::env::var_os("CORVID_REPLAY_MUTATE_JSON"),
        ) {
            let step = step
                .to_string_lossy()
                .parse::<usize>()
                .expect("CORVID_REPLAY_MUTATE_STEP must be a positive integer");
            let replacement: serde_json::Value = serde_json::from_str(&replacement.to_string_lossy())
                .expect("CORVID_REPLAY_MUTATE_JSON must contain valid JSON");
            b = b.mutation_replay_from(PathBuf::from(path), step, replacement);
        } else if let Some(model) = std::env::var_os("CORVID_REPLAY_MODEL") {
            b = b.differential_replay_from(PathBuf::from(path), model.to_string_lossy().into_owned());
        } else {
            b = b.replay_from(PathBuf::from(path));
        }
    }
    // The models, through the one wiring a built program and the
    // interpreter take: the test stand-in, the recorded answers the
    // configuration its host names chose, `CORVID_MODEL`, then every
    // provider.
    let recorded = crate::llm::answer_source::recorded_answers_for_library().map_err(|reason| format!("corvid: {reason}"))?;
    b = crate::llm::providers::with_model_wiring(b, recorded, &switches);

    b = b.tool_stand_ins(&switches);

    b = install_connectors(b)?;
    b = install_python_calls(b);
    // A library has no start of its own, so its Python is checked on its
    // first call, and a refusal answers that call and every later one.
    let runtime = check_python(with_model_declarations(refuse_unread_catalog(b.build())?))?;
    // The local embedding models the library imports (NL-3b, NL-5).
    super::model_exports::register_opened_embedders(&runtime);
    Ok(runtime)
}

/// Where a compiled run is recorded (lineage L5). What the environment asks
/// for comes first, by the rule every command follows
/// ([`crate::trace_switch::Recording`]): nothing, or the one file it names,
/// as the replay and differential tools name one. Otherwise the run follows the program's
/// `traces:` declaration, as `corvid serve` does: `traces: none` or no
/// declaration records nothing, and a block records under its location.
/// A location that cannot be opened is refused by name, as the server
/// refuses it: a binary stops, and a library refuses each call (LF-2b).
/// The collector, when the block exports, is reached trusting `trust`.
pub(super) fn build_tracer_from_env_or_default(trust: &crate::http_trust::HttpTrust) -> Result<Tracer, String> {
    let recording = Recording::from_environment().map_err(|reason| format!("corvid: {reason}"))?;
    let declared = REGISTERED_TRACES.get().map(|text| {
        serde_json::from_str::<crate::trace_directory::TracesDeclaration>(text)
            .unwrap_or_else(|reason| panic!("internal compiler error: the embedded `traces:` declaration does not read: {reason}"))
    });
    if recording != Recording::AsUsual {
        // The declared folder is not recorded in, and what it holds past
        // `keep:` still goes.
        if let Err(reason) = crate::trace_directory::clear_declared(declared.as_ref()) {
            say!("corvid: traces past the declared `keep:` could not be deleted: {reason}");
        }
        // The run's id is the one its file is named for, when the caller
        // gave it (`corvid run`); otherwise a fresh one.
        let run_id = std::env::var(crate::TRACE_RUN_ID_ENV).ok().filter(|id| !id.trim().is_empty()).unwrap_or_else(fresh_run_id);
        // Off or in the named file, so nothing is written in a folder.
        return Ok(recording.tracer(std::path::Path::new(""), run_id));
    }
    // A block that exports names its collector; one that is not set stops
    // the program now, as it stops `corvid serve` (lineage L4).
    if let Some(crate::trace_directory::TracesDeclaration::Record { export: Some(endpoint_env), export_auth, .. }) = &declared {
        match crate::run_export::RunExporter::from_endpoint_env(endpoint_env, export_auth.as_ref(), "corvid-native", trust) {
            Ok(exporter) => {
                let _ = RUN_EXPORTER.set(exporter);
            }
            Err(reason) => return Err(format!("corvid: {reason}")),
        }
    }
    crate::trace_directory::declared_tracer(declared.as_ref())
        .map_err(|reason| format!("corvid: {reason}"))
}

/// How this run's trace names its program: as the command that started it
/// says (`corvid run` names it), else, for a run recorded where its
/// `traces:` block says, by the way from that directory to the program's
/// root file, as `corvid serve` names it.
fn trace_source() -> Option<String> {
    if let Some(named) = std::env::var(crate::TRACE_SOURCE_ENV).ok().filter(|source| !source.is_empty()) {
        return Some(named);
    }
    // With recording off, or in a named file, the declared folder is not
    // read: reading it would make it.
    if Recording::from_environment() != Ok(Recording::AsUsual) {
        return None;
    }
    let declared = REGISTERED_TRACES.get().and_then(|text| serde_json::from_str::<crate::trace_directory::TracesDeclaration>(text).ok());
    crate::trace_directory::declared_trace_source(declared.as_ref())
}

/// The collector a compiled run is sent to when it ends, when its program's
/// `traces:` block declares `export:` (lineage L4).
static RUN_EXPORTER: std::sync::OnceLock<crate::run_export::RunExporter> = std::sync::OnceLock::new();

/// The collector a compiled run is sent to when it ends, if any.
pub(super) fn run_exporter() -> Option<&'static crate::run_export::RunExporter> {
    RUN_EXPORTER.get()
}

/// The `traces:` declaration the compiled program embeds, installed by its
/// `main`, or a library's first call, through [`corvid_register_traces`]
/// before the runtime is built. Unset when the program declares none.
static REGISTERED_TRACES: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Install the `traces:` declaration a native program embeds, so its runs
/// are recorded where the program says. The first call wins.
///
/// # Safety
/// `declaration` must be a live Corvid string holding the JSON the compiler
/// wrote with `trace_directory::traces_declaration_json`.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_traces(declaration: crate::abi::CorvidString) {
    if REGISTERED_TRACES.get().is_some() {
        return;
    }
    // SAFETY: the caller promises `declaration` is a live Corvid string.
    let text = unsafe { declaration.as_str() }.to_string();
    let _ = REGISTERED_TRACES.set(text);
}

// ------------------------------------------------------------
// Tests — internal only, exercise the safe Rust surface. The C-ABI
// path is covered by the corvid-codegen-cl parity harness once
// the early link flow lands.
// ------------------------------------------------------------
