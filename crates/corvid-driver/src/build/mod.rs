//! Build-to-disk helpers: compile a Corvid source file and write the
//! artifact (native binary, server, library or wasm) to `target/`.
//! `corvid build <file>` builds natively by default.
//!
//! Extracted from `lib.rs` as part of Phase 20i responsibility
//! decomposition (20i-audit-driver-d).

use super::{
    compile_checked_at_path, load_corvid_config_for, lower_driver_file_with_notes,
    program_warnings, typecheck_driver_file, Diagnostic, PythonFiles,
};
pub use corvid_codegen_cl::BuildTarget;
use corvid_codegen_cl::route_runner::ServerRefusal;
use corvid_ir::IrFile;
use corvid_resolve::Resolved;
use corvid_syntax::{lex, parse_file};
use corvid_types::{Checked, CorvidConfig, EffectRegistry};
use std::path::{Path, PathBuf};

mod models_beside;
pub(crate) use models_beside::place_models_beside;
mod python_beside;
mod python_bundle;
pub use python_beside::PythonNeeds;
pub(crate) use python_beside::{bundled_for_the_built_program, place_python_beside, python_calls_fingerprint};
pub use python_beside::undeclared_python;
mod answers_beside;
mod trust_beside;
mod catalog_descriptor;
mod claim_coverage;
mod browser_imports;
mod server_libraries;
mod server_render;
mod shared_server_build;
mod live_socket_render;
mod python_host_render;
mod server_start_render;
mod run_receipts_render;
pub use catalog_descriptor::build_catalog_descriptor_for_source;
use catalog_descriptor::emit_catalog_descriptor;
use claim_coverage::validate_signed_claim_coverage;
use server_render::{
    render_axum_server_source, render_server_cargo_toml, HandlerFile, server_binary_path_for, server_package_name,
};

/// What a failed native build says. A program with no agent to start with
/// is told so in that sentence alone; any other failure is the code
/// generator's and is named as one.
fn native_build_failure(error: corvid_codegen_cl::CodegenError) -> anyhow::Error {
    match error.kind {
        corvid_codegen_cl::CodegenErrorKind::NoEntryAgent(_) => crate::refused::refused(error.to_string()),
        _ => anyhow::anyhow!("native codegen failed: {error}"),
    }
}

#[cfg(test)]
mod tests;

/// Compile `source_path` to a native binary under `<project>/target/bin/`.
///
/// Layout convention: if the source is inside a
/// `src/` directory, output goes to a sibling `target/bin/<stem>[.exe]`.
/// Otherwise, output goes alongside the source in `./target/bin/`.
pub fn build_native_to_disk(
    source_path: &Path,
    extra_tool_libs: &[&Path],
) -> anyhow::Result<NativeBuildOutput> {
    build_native_entry(source_path, extra_tool_libs, NativeProduct::Entry, &NativeBuildOptions::default())
}

/// What a native build is given beyond its source and tools: today, the
/// standalone Python a site with no network already downloaded.
#[derive(Debug, Clone, Default)]
pub struct NativeBuildOptions {
    /// The file `corvid build --python-from` names: the standalone Python
    /// `[python] bundle` declares, checked against the same pin as a
    /// download. Refused when `corvid.toml` declares no bundle.
    pub python_from: Option<PathBuf>,
    /// `corvid build --for-tests`: the build is for tests, so what it
    /// makes may be started with a test switch set
    /// (`corvid_runtime::test_switches`). Not built yet: the mark this
    /// puts in what is built, and the cache keys that tell a test build
    /// from a plain one. Until then every built program reads the
    /// switches, whatever this says.
    pub for_tests: bool,
}

impl NativeBuildOptions {
    /// The options of a build for tests, for a test that calls a build
    /// function directly. Nothing in the environment asks for a test
    /// build: a test asks here, or with `corvid build --for-tests`
    /// (`corvid_test_paths::corvid_build_for_tests`).
    pub fn for_tests() -> Self {
        Self { for_tests: true, ..Self::default() }
    }
}

/// [`build_native_to_disk`], with `options`.
pub fn build_native_to_disk_with(
    source_path: &Path,
    extra_tool_libs: &[&Path],
    options: &NativeBuildOptions,
) -> anyhow::Result<NativeBuildOutput> {
    build_native_entry(source_path, extra_tool_libs, NativeProduct::Entry, options)
}

/// [`build_job_runner_to_disk`], with `options`.
pub fn build_job_runner_to_disk_with(
    source_path: &Path,
    extra_tool_libs: &[&Path],
    options: &NativeBuildOptions,
) -> anyhow::Result<NativeBuildOutput> {
    build_native_entry(source_path, extra_tool_libs, NativeProduct::JobRunner, options)
}

/// Build `source_path` into a job runner (native durable jobs ND-2): one
/// binary that runs whichever agent its durable job names, bound to the job
/// by `CORVID_JOB_QUEUE` and `CORVID_JOB_ID`. The program's own tools are
/// reached at run time, from the library `CORVID_TOOLS_CDYLIB` names, so
/// `extra_tool_libs` must be empty (worker tools WT-2). It is written beside the
/// program's native binary as `<stem>-jobs`, with the same `corvid.toml`
/// and models.
pub fn build_job_runner_to_disk(
    source_path: &Path,
    extra_tool_libs: &[&Path],
) -> anyhow::Result<NativeBuildOutput> {
    build_native_entry(source_path, extra_tool_libs, NativeProduct::JobRunner, &NativeBuildOptions::default())
}

/// Which native binary a build produces.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NativeProduct {
    /// The entry agent's program.
    Entry,
    /// The entry program a built server's wrapper launches per request.
    ServerEntry,
    /// A job runner.
    JobRunner,
}

fn build_native_entry(
    source_path: &Path,
    extra_tool_libs: &[&Path],
    product: NativeProduct,
    options: &NativeBuildOptions,
) -> anyhow::Result<NativeBuildOutput> {
    let source = std::fs::read_to_string(source_path)
        .map_err(|e| anyhow::anyhow!("cannot read `{}`: {}", source_path.display(), e))?;

    let config = load_corvid_config_for(source_path);
    // A standalone Python given for a project that bundles none is refused
    // before anything is compiled, never ignored.
    if let Some(refusal) = python_beside::python_from_without_bundle(config.as_ref(), options.python_from.as_deref()) {
        anyhow::bail!(refusal);
    }
    // Compiled as `corvid check` checks it, so the build shows the same
    // warnings, whether it builds or stops.
    let (checked, ir) = compile_checked_at_path(&source, source_path, config.as_ref());
    let warnings = checked.warnings;
    match ir.ok_or(checked.diagnostics) {
        Err(diagnostics) => Ok(NativeBuildOutput {
            source,
            output_path: None,
            server_routes: Vec::new(), start_route_lines: Vec::new(),
            checks_tables: false,
            checks_python: false,
            diagnostics,
            warnings,
        }),
        Ok(mut ir) => {
            // A server whose program declares routes is served by them: its
            // binary is a route runner, and its handlers stay.
            // A program with actions and no routes is one too: `corvid
            // serve` serves its actions, so a built server does, and never
            // runs its entry agent for every path instead.
            let serves_routes = product == NativeProduct::ServerEntry && (ir.servers.iter().any(|server| !server.routes.is_empty()) || !ir.actions.is_empty());
            // What the contract says about the actions, read once: which run
            // only as durable jobs, and which are offered to assistants.
            let (durable, assistant_tools) = if serves_routes && !ir.actions.is_empty() {
                match crate::compile_to_application_contract_with_config(&source, &source_path.display().to_string(), "", config.as_ref()) {
                    Ok(contract) => (contract.durable_action_names(), corvid_abi::assistant_tools::offered(&contract)),
                    Err(diagnostics) => return Ok(NativeBuildOutput { source, output_path: None, server_routes: Vec::new(), start_route_lines: Vec::new(), checks_tables: false, checks_python: false, diagnostics, warnings }),
                }
            } else {
                Default::default()
            };
            let server_routes = if serves_routes {
                // An action that runs only as a durable job (it can reach a
                // `with batch` prompt) is called for a run receipt, which a
                // built server does not give yet. The contract decides
                // which actions those are, as it does for `corvid serve`.
                let durable: Vec<String> = durable
                    .iter()
                    .map(|action| format!("action `{action}`: it runs as a durable job, called for a run receipt, which is given under `corvid serve` only for now"))
                    .collect();
                // A request that waits for approval is held as its
                // arguments, an upload by its checksum with its file kept;
                // one that cannot be held is refused.
                let unheld: Vec<ServerRefusal> = durable
                    .into_iter()
                    .chain(corvid_runtime::held_requests::unholdable_entry_points(&ir))
                    .map(ServerRefusal::served_by_corvid_serve)
                    .collect();
                let routes = match corvid_codegen_cl::route_runner::runner_routes(&ir) {
                    Ok(routes) if unheld.is_empty() => Ok(routes),
                    Ok(_) => Err(unheld),
                    Err(refused) => Err(refused.into_iter().chain(unheld).collect::<Vec<_>>()),
                };
                match routes {
                    Ok(routes) => routes,
                    Err(refused) => {
                        return Ok(NativeBuildOutput {
                            source,
                            output_path: None,
                            server_routes: Vec::new(), start_route_lines: Vec::new(),
                            checks_tables: false,
                            checks_python: false,
                            diagnostics: refused
                                .into_iter()
                                .map(|refusal| Diagnostic {
                                    origin: None,
                                    span: corvid_ast::Span::new(0, 0),
                                    message: format!("`{}` cannot be built as a server yet: {}", source_path.display(), refusal.reason),
                                    hint: refusal
                                        .runs_under_corvid_serve
                                        .then(|| "serve it with `corvid serve`, which runs it as written".into()),
                                    code: "E1002",
                                })
                                .collect(),
                            warnings,
                        });
                    }
                }
            } else {
                Vec::new()
            };
            if product == NativeProduct::Entry {
                if let Some(no_entry) = ir.no_entry_agent_sentence(Some(source_path), corvid_ir::StartedBy::Build) {
                    return Err(crate::refused::refused(no_entry));
                }
            }
            if product == NativeProduct::ServerEntry && !serves_routes {
                // The wrapper launches the CLI entry point. Synthetic handlers
                // take HTTP context supplied only by the source-backed router.
                let handlers: std::collections::HashSet<_> = ir
                    .servers
                    .iter()
                    .flat_map(|server| &server.routes)
                    .map(|route| (route.handler_agent.as_str(), route.span))
                    .collect();
                ir.agents
                    .retain(|agent| !handlers.contains(&(agent.name.as_str(), agent.span)));
            }
            // What `corvid run --target native` refuses, a native build
            // refuses too, by name and before compiling, never as a link
            // error after it.
            // A job runner reaches the program's own tools at run time,
            // from the library its worker names (worker tools WT-2), so it
            // links none and needs none to build.
            if product == NativeProduct::JobRunner && !extra_tool_libs.is_empty() {
                anyhow::bail!(
                    "a job runner loads the program's tools when it runs, from the library its worker is started with (`corvid jobs run --with-tools-cdylib <library>`); build it without `--with-tools-lib`"
                );
            }
            let tools_supplied = !extra_tool_libs.is_empty() || product == NativeProduct::JobRunner;
            // A job runner compiles the program without the agents that take
            // a `Caller` and those reaching one (WT-3); the rest is judged.
            let runner_program = (product == NativeProduct::JobRunner).then(|| corvid_codegen_cl::job_runner_program::job_runner_program(&ir));
            let judged = runner_program.as_ref().unwrap_or(&ir);
            let refusal = if serves_routes {
                crate::native_ability::native_refusal_for_route_runner(judged, tools_supplied)
            } else {
                crate::native_ability::native_refusal(judged, tools_supplied)
            };
            if let Err(refusal) = refusal {
                return Ok(NativeBuildOutput {
                    output_path: None,
                    server_routes: Vec::new(), start_route_lines: Vec::new(),
                    checks_tables: false,
                    checks_python: false,
                    diagnostics: vec![native_refusal_diagnostic(&refusal, judged, source_path, &source)],
                    source,
                    warnings,
                });
            }
            // A program that imports Python declares which Python it runs,
            // and this `corvid` has the plugin to put beside it, or the
            // build stops here, before anything is compiled.
            let python = python_beside::PythonBuild::of(source_path, &ir, config.as_ref(), options.python_from.as_deref(), python_beside::installed_plugin)?;
            if let Some(warning) = python_beside::unused_bundle(&ir, config.as_ref()) {
                eprintln!("{warning}");
            }
            let bin_dir = native_output_dir_for(source_path);
            let stem = source_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("program")
                .to_string();
            let requested = match product {
                NativeProduct::JobRunner => bin_dir.join(format!("{stem}-jobs")),
                // A server's route runner has a name of its own, so a plain
                // build of the same program never replaces it, nor it the
                // program.
                NativeProduct::ServerEntry => bin_dir.join(format!("{stem}-routes")),
                NativeProduct::Entry => bin_dir.join(&stem),
            };
            // Production users pass `--with-tools-lib` to the CLI;
            // this path is the one hit by that flow and by tool-free
            // `corvid build --target=native`.
            // Empty tools-lib list = no user tool crates linked — tool-using
            // programs fail at link time with an unresolved-symbol
            // error that surfaces the missing tool by name.
            // A job runner checks them before it reads its job, as `corvid
            // jobs run` checks them before it takes work.
            // A plain program checks them before its entry agent runs, as
            // `corvid run` checks them before it runs the program.
            let checks_at_start = matches!(product, NativeProduct::JobRunner | NativeProduct::Entry) || (matches!(product, NativeProduct::ServerEntry) && serves_routes);
            let checked = if checks_at_start { declared_tables(&ir, &source, source_path) } else { Vec::new() };
            // What the migrations beside the built program must hold, from
            // the same function `corvid serve` asks. The program compiled
            // above, so this reads; if it does not, the build stops, never
            // shipping a server that skips the check.
            let declared_schemas = if checks_at_start {
                match crate::declared_schemas(&source, source_path) {
                    Ok(declared) => declared,
                    Err(diagnostics) => return Ok(NativeBuildOutput { source, output_path: None, server_routes: Vec::new(), start_route_lines: Vec::new(), checks_tables: false, checks_python: false, diagnostics, warnings }),
                }
            } else {
                corvid_runtime::tables::DeclaredSchemas::default()
            };
            // A build for tests marks what it makes; only that honours a
            // test switch (`corvid_runtime::test_switches`).
            // The settings it carries, read once: what is recorded in the
            // program is what is put beside it.
            let settings = settings_to_carry(source_path)?;
            let built_for = corvid_codegen_cl::BuiltFor { tests: options.for_tests, settings: settings.recorded(), ..Default::default() };
            let produced = match product {
                NativeProduct::JobRunner => corvid_codegen_cl::build_job_runner_to_disk_with(&ir, &stem, &requested, extra_tool_libs, &checked, &declared_schemas, built_for),
                NativeProduct::ServerEntry if serves_routes => {
                    // Its signed-in routes are checked by the roles the
                    // program's `identity` block declares.
                    let identity = crate::declared_identity(&source)
                        .map(|identity| corvid_codegen_cl::route_runner::RunnerIdentity {
                            role_permissions: identity.role_permissions(),
                            declaration: serde_json::to_value(&identity).unwrap_or(serde_json::Value::Null),
                        });
                    // The server asks its runner about these before it
                    // listens: the tables `corvid serve` checks at start.
                    let facts = corvid_codegen_cl::route_runner::RunnerFacts { identity, checked_tables: checked.clone(), declared_schemas: declared_schemas.clone(), asks_a_model: !ir.prompts.is_empty(), forms: ir.forms.clone(), retries_answered_ms: ir.servers.iter().find_map(|server| server.retries_answered_ms), assistant_tools: assistant_tools.clone() };
                    corvid_codegen_cl::build_route_runner_to_disk_with(&ir, &stem, &requested, extra_tool_libs, &facts, built_for)
                }
                NativeProduct::Entry => {
                    let start = corvid_codegen_cl::StartTables { checked: &checked, declared: &declared_schemas };
                    corvid_codegen_cl::build_program_to_disk_with(&ir, &stem, &requested, extra_tool_libs, Some(start), built_for)
                }
                NativeProduct::ServerEntry => {
                    // Its server asks it whether it is ready, and for its
                    // contract, as it asks a route runner.
                    let built_for = corvid_codegen_cl::BuiltFor { answers_server_checks: true, ..built_for };
                    corvid_codegen_cl::build_native_to_disk_with(&ir, &stem, &requested, extra_tool_libs, built_for)
                }
            }
            .map_err(native_build_failure)?;
            settings.put_beside(&produced)?;
            // And the certificate authorities that `corvid.toml` trusts.
            for placed in trust_beside::place_trust_beside(source_path, &produced)? {
                eprintln!("placed certificate authority `{}` beside the binary", placed.display());
            }
            // And the recordings it answers from, when its project says so.
            if let Some(placed) = answers_beside::place_answers_beside(source_path, &produced)? {
                eprintln!("placed answers `{}` beside the binary", placed.display());
            }
            // The models it imports travel beside it too (NL-2b).
            for placed in place_models_beside(source_path, &ir, &produced)? {
                eprintln!("placed model `{}` beside the binary", placed.display());
            }
            // And its Python: the project's files, the plugin, and what the
            // machine that runs it needs.
            if let Some(python) = &python {
                let placed = python.place(&produced)?;
                for file in &placed.files {
                    eprintln!("placed Python file `{}` beside the binary", file.display());
                }
                eprintln!("placed the Python plugin `{}` beside the binary", placed.plugin.display());
                if let Some(bundle) = &placed.bundle {
                    eprintln!("placed the standalone Python `{}` beside the binary", bundle.display());
                }
                // A bundle is checked against the program here, by the
                // program's own start check, so an import it cannot serve
                // stops the build, not the machine it is copied to.
                python.check_bundle(&produced)?;
                for line in python.needs.lines() {
                    eprintln!("{line}");
                }
            }
            let start_route_lines = if serves_routes { crate::start_routes::start_route_lines(&ir, signs_in(&server_routes, &source)) } else { Vec::new() };
            Ok(NativeBuildOutput {
                source,
                output_path: Some(produced),
                checks_tables: !checked.is_empty(),
                // A route runner answers the Python start check, which its
                // server asks once before it listens.
                checks_python: python.is_some() && serves_routes,
                server_routes,
                start_route_lines,
                diagnostics: Vec::new(),
                warnings,
            })
        }
    }
}

/// The diagnostic a native build stops with for `refusal`: the message
/// says where it is, and the diagnostic points there.
fn native_refusal_diagnostic(refusal: &crate::native_ability::NativeRefusal, ir: &corvid_ir::IrFile, source_path: &std::path::Path, source: &str) -> Diagnostic {
    let place = refusal.location(ir, source);
    Diagnostic {
        origin: place.as_ref().and_then(|located| Some((located.module.clone()?, located.source.clone()))),
        span: place.map_or(corvid_ast::Span::new(0, 0), |located| located.span),
        message: format!("`{}` cannot be built as native code yet: {}", source_path.display(), refusal.describe(ir, source_path, source)),
        hint: Some("run it with `corvid run`, serve it with `corvid serve`, or package it with `corvid build --target web`".into()),
        code: "E1001",
    }
}

pub struct NativeBuildOutput {
    pub source: String,
    pub output_path: Option<PathBuf>,
    /// The routes a server build's route runner serves, by position;
    /// empty for any other build.
    pub server_routes: Vec<corvid_codegen_cl::route_runner::RunnerRoute>,
    /// The routes the built server lists as it starts, in the words
    /// `corvid serve` lists them (`crate::start_routes`).
    pub start_route_lines: Vec<String>,
    /// Whether a server build's runner checks the program's tables before
    /// the server listens: it serves routes and declares a table.
    pub checks_tables: bool,
    /// Whether a server build's runner checks, before the server listens,
    /// that the machine has what the program's Python calls need: it
    /// serves routes and imports Python.
    pub checks_python: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// The warnings `corvid check` shows for the program, whether or not
    /// it built.
    pub warnings: Vec<Diagnostic>,
}

pub struct ServerBuildOutput {
    pub source: String,
    pub output_path: Option<PathBuf>,
    pub handler_path: Option<PathBuf>,
    pub diagnostics: Vec<Diagnostic>,
    /// The warnings `corvid check` shows for the program.
    pub warnings: Vec<Diagnostic>,
}

pub struct TargetBuildOutput {
    pub source: String,
    pub output_path: Option<PathBuf>,
    pub header_path: Option<PathBuf>,
    pub abi_descriptor_path: Option<PathBuf>,
    pub diagnostics: Vec<Diagnostic>,
    /// The warnings `corvid check` shows for the program.
    pub warnings: Vec<Diagnostic>,
    /// True when an ed25519 attestation envelope was signed and
    /// embedded into the cdylib at this build. False for unsigned
    /// builds, every non-cdylib target, and any frontend-error path.
    pub signed: bool,
}

/// Caller-provided signing material for the cdylib path. CLI parses
/// the key + label once at flag-parse time and hands the resolved
/// pair to the driver; the driver does not re-touch env vars or key
/// files itself.
pub struct SigningRequest {
    pub key: ed25519_dalek::SigningKey,
    pub key_id: String,
}

pub struct WasmBuildOutput {
    pub source: String,
    pub wasm_path: Option<PathBuf>,
    pub js_loader_path: Option<PathBuf>,
    pub quantity_loader: Option<String>,
    pub ts_types_path: Option<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub diagnostics: Vec<Diagnostic>,
    /// The warnings `corvid check` shows for the program.
    pub warnings: Vec<Diagnostic>,
}

pub struct AbiBuildOutput {
    pub source: String,
    pub descriptor_json: Option<String>,
    pub descriptor_hash: Option<[u8; 32]>,
    pub diagnostics: Vec<Diagnostic>,
}

pub(super) struct FrontendBundle {
    modules: Option<corvid_resolve::ModuleResolution>,
    pub source: String,
    pub file: corvid_ast::File,
    pub resolved: Resolved,
    pub checked: Checked,
    pub ir: IrFile,
    pub effect_registry: EffectRegistry,
    /// The warnings `corvid check` shows for the program.
    pub warnings: Vec<Diagnostic>,
}

/// A program the front end refused: its errors, and the warnings
/// `corvid check` shows beside them.
pub(super) struct FrontendRefusal {
    pub diagnostics: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}



pub fn build_target_to_disk(
    source_path: &Path,
    target: BuildTarget,
    emit_header: bool,
    emit_abi_descriptor: bool,
    extra_tool_libs: &[&Path],
    signing: Option<SigningRequest>,
) -> anyhow::Result<TargetBuildOutput> {
    build_target_to_disk_with(source_path, target, emit_header, emit_abi_descriptor, extra_tool_libs, signing, &NativeBuildOptions::default())
}

/// [`build_target_to_disk`], with `options`: a build for tests marks the
/// program or library it makes.
pub fn build_target_to_disk_with(
    source_path: &Path,
    target: BuildTarget,
    emit_header: bool,
    emit_abi_descriptor: bool,
    extra_tool_libs: &[&Path],
    signing: Option<SigningRequest>,
    options: &NativeBuildOptions,
) -> anyhow::Result<TargetBuildOutput> {
    let built_for = corvid_codegen_cl::BuiltFor { tests: options.for_tests, ..Default::default() };
    if signing.is_some() && !matches!(target, BuildTarget::Cdylib) {
        return Err(anyhow::anyhow!(
            "signing is only supported for cdylib targets — descriptor attestations are bound to the embedded cdylib descriptor symbol"
        ));
    }
    let source = std::fs::read_to_string(source_path)
        .map_err(|e| anyhow::anyhow!("cannot read `{}`: {}", source_path.display(), e))?;

    let config = load_corvid_config_for(source_path);
    match build_frontend_bundle(&source, source_path, config.as_ref()) {
        Err(FrontendRefusal { diagnostics, warnings }) => Ok(TargetBuildOutput {
            source,
            output_path: None,
            header_path: None,
            abi_descriptor_path: None,
            diagnostics,
            warnings,
            signed: false,
        }),
        Ok(frontend) => {
            let out_dir = target_output_dir_for(source_path, target);
            let stem = source_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("program")
                .to_string();
            let requested = out_dir.join(&stem);
            // A shared library that imports Python declares which Python it
            // runs and has the plugin to put beside it, as a program does,
            // or the build stops here. A static library is linked into its
            // host's own executable, so it has no file of its own to keep
            // its Python beside, and is refused by name.
            let python = match target {
                // A library carrying its own Python is not built yet: refused
                // by name, never placed where the library would not look.
                BuildTarget::Cdylib if config.as_ref().is_some_and(|config| config.python.bundle.is_some()) && frontend.ir.tools.iter().any(|tool| tool.python.is_some()) => return Err(crate::refused::refused(format!(
                    "`{}` imports Python and its `corvid.toml` declares `[python] bundle`, and a library cannot carry its own Python yet. \
                     Declare the Python it opens with `[python] library` instead, or build a program or a server, which can carry it",
                    source_path.display()
                ))),
                BuildTarget::Cdylib => python_beside::PythonBuild::of(source_path, &frontend.ir, config.as_ref(), None, python_beside::installed_plugin)?,
                BuildTarget::Staticlib if frontend.ir.tools.iter().any(|tool| tool.python.is_some()) => return Err(crate::refused::refused(format!(
                    "`{}` imports Python, and a static library cannot call Python yet: it has no file of its own to keep its Python \
                     files and plugin beside. Build it with `--target cdylib`",
                    source_path.display()
                ))),
                _ => None,
            };
            let catalog_descriptor = if matches!(target, BuildTarget::Cdylib) {
                Some(emit_catalog_descriptor(source_path, &frontend)?)
            } else {
                None
            };
            if signing.is_some() {
                let descriptor = catalog_descriptor
                    .as_ref()
                    .expect("signed builds are only supported for cdylib descriptors");
                validate_signed_claim_coverage(&frontend.file, &descriptor.json)?;
            }
            // Sign the descriptor JSON now so the envelope is locked
            // before any codegen happens. The DSSE PAE binds the
            // signature to (payloadType, payload), so even if the
            // verifier later sees a binary with a tampered descriptor
            // section, the signature won't match the recovered
            // payload.
            let attestation_bytes = match (&catalog_descriptor, &signing) {
                (Some(descriptor), Some(req)) => {
                    let envelope = corvid_abi::sign_envelope(
                        descriptor.json.as_bytes(),
                        corvid_abi::CORVID_ABI_ATTESTATION_PAYLOAD_TYPE,
                        &req.key,
                        &req.key_id,
                    );
                    let envelope_json = serde_json::to_vec(&envelope)
                        .map_err(|e| anyhow::anyhow!("serialize attestation envelope: {e}"))?;
                    Some(corvid_abi::attestation_to_embedded_bytes(&envelope_json))
                }
                _ => None,
            };
            let signed = attestation_bytes.is_some();
            let produced = match target {
                BuildTarget::Native => {
                    // The program checks its tables before it starts, as a
                    // program `corvid build` makes does.
                    let checked = declared_tables(&frontend.ir, &source, source_path);
                    let declared = crate::declared_schemas(&source, source_path)
                        .map_err(|diagnostics| anyhow::anyhow!("{}", crate::render_all_pretty(&diagnostics, source_path, &source)))?;
                    let start = corvid_codegen_cl::StartTables { checked: &checked, declared: &declared };
                    corvid_codegen_cl::build_program_to_disk_with(&frontend.ir, &stem, &requested, extra_tool_libs, Some(start), built_for)
                }
                BuildTarget::Cdylib | BuildTarget::Staticlib => {
                    // Its calls check its tables until they are ready, as a
                    // built program checks them before it starts.
                    let checked = declared_tables(&frontend.ir, &source, source_path);
                    let declared = crate::declared_schemas(&source, source_path)
                        .map_err(|diagnostics| anyhow::anyhow!("{}", crate::render_all_pretty(&diagnostics, source_path, &source)))?;
                    corvid_codegen_cl::build_checked_library_to_disk_with(
                        &frontend.ir,
                        &stem,
                        &requested,
                        target,
                        extra_tool_libs,
                        catalog_descriptor
                            .as_ref()
                            .map(|descriptor| descriptor.embedded_bytes.as_slice()),
                        attestation_bytes.as_deref(),
                        Some(corvid_codegen_cl::StartTables { checked: &checked, declared: &declared }),
                        built_for,
                    )
                }
            }
            .map_err(native_build_failure)?;
            // The models it imports travel beside it: a library opens them
            // beside its own file when it starts (NL-2b, NL-5).
            for placed in place_models_beside(source_path, &frontend.ir, &produced)? {
                eprintln!("placed model `{}` beside `{}`", placed.display(), produced.display());
            }
            // And its Python: the project's files, the plugin and the
            // `corvid.toml` that says which Python, all beside the library,
            // where its first call looks for them.
            if let Some(python) = &python {
                let placed = python.place_beside_library(&produced)?;
                carry_config_beside(source_path, &produced)?;
                for file in &placed.files {
                    eprintln!("placed Python file `{}` beside the library", file.display());
                }
                eprintln!("placed the Python plugin `{}` beside the library", placed.plugin.display());
                for line in python.needs.library_lines() {
                    eprintln!("{line}");
                }
            }

            let header_path = if emit_header {
                let header = corvid_c_header::emit_header(
                    &frontend.ir,
                    &corvid_c_header::HeaderOptions {
                        library_name: stem.clone(),
                    },
                );
                let path = out_dir.join(format!("lib_{stem}.h"));
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, header)?;
                Some(path)
            } else {
                None
            };

            let abi_descriptor_path = if emit_abi_descriptor {
                let descriptor_json = if let Some(descriptor) = &catalog_descriptor {
                    descriptor.json.clone()
                } else {
                    emit_catalog_descriptor(source_path, &frontend)?.json
                };
                let path = out_dir.join(format!("{stem}.corvid-abi.json"));
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, descriptor_json)?;
                Some(path)
            } else {
                None
            };

            Ok(TargetBuildOutput {
                source,
                output_path: Some(produced),
                header_path,
                abi_descriptor_path,
                diagnostics: Vec::new(),
                warnings: frontend.warnings,
                signed,
            })
        }
    }
}

pub fn build_wasm_to_disk(source_path: &Path) -> anyhow::Result<WasmBuildOutput> {
    build_wasm_with_component_locations(source_path, 0, &[])
}

/// The author's `path:line:column` for a 1-based `line` of a staged
/// `src/events.cor`, when that line is one of the component handlers the web
/// build appended starting at `first_component_line`. The one reading of the
/// mapping: a running handler's location and a compile error in a generated
/// handler both go through it.
pub fn component_location<'a>(
    line: usize,
    first_component_line: usize,
    component_locations: &'a [String],
) -> Option<&'a String> {
    line.checked_sub(first_component_line).and_then(|index| component_locations.get(index))
}

/// Compile a staged browser entry, mapping its appended component handler lines
/// back to the author's project-relative file, line and column.
pub fn build_wasm_with_component_locations(
    source_path: &Path,
    first_component_line: usize,
    component_locations: &[String],
) -> anyhow::Result<WasmBuildOutput> {
    let source = std::fs::read_to_string(source_path)
        .map_err(|e| anyhow::anyhow!("cannot read `{}`: {}", source_path.display(), e))?;

    let config = load_corvid_config_for(source_path);
    let browser_events = source_path.canonicalize()?.ends_with("src/events.cor");
    let parser = if browser_events {
        corvid_syntax::parser::parse_browser_exports
    } else {
        parse_file
    };
    match build_frontend_bundle_with_parser(&source, source_path, config.as_ref(), parser) {
        Err(FrontendRefusal { diagnostics, warnings }) => Ok(WasmBuildOutput {
            source,
            wasm_path: None,
            js_loader_path: None,
            quantity_loader: None,
            ts_types_path: None,
            manifest_path: None,
            diagnostics,
            warnings,
        }),
        Ok(frontend) => {
            if browser_events {
                browser_imports::check(&frontend, source_path)?;
            }
            let out_dir = wasm_output_dir_for(source_path);
            let stem = source_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("program")
                .to_string();
            let imported = frontend.modules.as_ref().map(|modules| {
                corvid_ir::imported_source_modules(&frontend.resolved, modules)
            }).unwrap_or_default();
            let entry = source_path.canonicalize()?;
            let project = entry.ancestors().find(|p| p.file_name().is_some_and(|n| n == "src"))
                .and_then(Path::parent).or_else(|| entry.parent()).unwrap_or(&entry);
            let locate = |id, span: corvid_ast::Span| {
                let (path, text) = match imported.get(&id) {
                    Some(module) => (module.path.as_path(), module.source.as_str()),
                    None => (entry.as_path(), source.as_str()),
                };
                let path = path.strip_prefix(project).unwrap_or_else(|_| Path::new(path.file_name().unwrap_or_default()));
                // The one line-and-column reading: an offset inside a
                // character of a non-ASCII line no longer loses the location.
                let (line, column) = corvid_ast::line_column(text, span.start);
                if !imported.contains_key(&id) {
                    if let Some(location) = component_location(line, first_component_line, component_locations) {
                        return Some(location.clone());
                    }
                }
                Some(format!("{}:{line}:{column}", path.to_string_lossy().replace('\\', "/")))
            };
            let artifacts = corvid_codegen_wasm::emit_wasm_with_locations(&frontend.ir, &stem, &locate)
                .map_err(|e| anyhow::anyhow!("wasm codegen failed: {e}"))?;
            std::fs::create_dir_all(&out_dir)?;
            let wasm_path = out_dir.join(format!("{stem}.wasm"));
            let js_loader_path = out_dir.join(format!("{stem}.js"));
            let ts_types_path = out_dir.join(format!("{stem}.d.ts"));
            let manifest_path = out_dir.join(format!("{stem}.corvid-wasm.json"));
            std::fs::write(&wasm_path, artifacts.wasm)?;
            std::fs::write(&js_loader_path, artifacts.js_loader)?;
            std::fs::write(&ts_types_path, artifacts.ts_types)?;
            std::fs::write(&manifest_path, artifacts.manifest_json)?;
            Ok(WasmBuildOutput {
                source,
                wasm_path: Some(wasm_path),
                js_loader_path: Some(js_loader_path),
                quantity_loader: artifacts.quantity_loader,
                ts_types_path: Some(ts_types_path),
                manifest_path: Some(manifest_path),
                diagnostics: Vec::new(),
                warnings: frontend.warnings,
            })
        }
    }
}

/// Every table the program declares, as the runtime describes it: the
/// tables `corvid serve` checks before it listens
/// (`tables_at_start`), and a built server's runner and a job
/// runner check the same.
pub fn declared_tables(ir: &corvid_ir::IrFile, source: &str, source_path: &Path) -> Vec<corvid_runtime::tables::DeclaredTable> {
    crate::program_tables(ir, source, source_path)
        .iter()
        .filter_map(|table| {
            let record = ir.types.iter().find(|ty| ty.id == table.def_id)?;
            Some(corvid_runtime::tables::DeclaredTable::from_ir(table, record))
        })
        .collect()
}

/// The cargo a server build compiles its wrapper with: `CARGO` when set,
/// as cargo sets it for its own children, or `cargo` on the path.
fn server_build_cargo() -> std::ffi::OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

/// Whether a server build can run here. A server build compiles a small
/// Rust program around the compiled handlers with cargo, so it needs Rust;
/// a plain `corvid build` and the built server itself do not. The refusal
/// says so, with the line that installs Rust, before any work is done.
pub fn server_build_toolchain_status() -> Result<(), ServerToolchainMissing> {
    toolchain_status_of(&server_build_cargo())
}

/// Why a server build cannot run here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerToolchainMissing {
    /// cargo cannot be started: Rust is not installed.
    NotInstalled,
    /// cargo is there and did not run; the first line it said.
    DidNotRun(String),
}

impl std::fmt::Display for ServerToolchainMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotInstalled => f.write_str(SERVER_BUILD_NEEDS_RUST),
            Self::DidNotRun(said) => write!(f, "{SERVER_BUILD_CARGO_FAILED} `cargo --version` said: {said}"),
        }
    }
}

/// [`server_build_toolchain_status`] for the cargo `cargo` names. A cargo
/// that cannot be started is not installed. One that starts and fails,
/// such as rustup's with no toolchain chosen for this home folder, is
/// there: it is refused in its own words, never called missing.
fn toolchain_status_of(cargo: &std::ffi::OsStr) -> Result<(), ServerToolchainMissing> {
    let ran = std::process::Command::new(cargo)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output();
    match ran {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stderr);
            let said = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("nothing");
            Err(ServerToolchainMissing::DidNotRun(said.to_string()))
        }
        Err(_) => Err(ServerToolchainMissing::NotInstalled),
    }
}

/// What a server build is told when cargo is there and does not run.
pub const SERVER_BUILD_CARGO_FAILED: &str = "`corvid build --target server` compiles a small Rust program around your handlers with cargo, and cargo is installed here but did not run. With rustup, `rustup default stable` chooses a toolchain for this home folder; then build again.";

/// What a server build without Rust is told, and what `corvid doctor` says.
pub const SERVER_BUILD_NEEDS_RUST: &str = "`corvid build --target server` needs Rust: it compiles a small Rust program around your handlers with cargo, which is not installed here. Install Rust with `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (or see https://rustup.rs), then build again. The first server build also downloads Rust libraries from crates.io. A plain `corvid build`, and the built server once made, need no Rust.";

/// Whether a built server signs people in: a program with routes and an
/// `identity` block does, through its runner.
fn signs_in(server_routes: &[corvid_codegen_cl::route_runner::RunnerRoute], source: &str) -> bool {
    !server_routes.is_empty() && crate::declared_identity(source).is_some()
}

pub fn build_server_to_disk(
    source_path: &Path,
    extra_tool_libs: &[&Path],
) -> anyhow::Result<ServerBuildOutput> {
    build_server_to_disk_with(source_path, extra_tool_libs, &NativeBuildOptions::default())
}

/// [`build_server_to_disk`], with `options`.
pub fn build_server_to_disk_with(
    source_path: &Path,
    extra_tool_libs: &[&Path],
    options: &NativeBuildOptions,
) -> anyhow::Result<ServerBuildOutput> {
    server_build_toolchain_status().map_err(|missing| anyhow::Error::msg(missing.to_string()))?;
    // Refused here, before any work, when the shared folder cannot be used.
    let shared_build_folder = shared_server_build::cargo_arguments()?;
    let native = build_native_entry(source_path, extra_tool_libs, NativeProduct::ServerEntry, options)?;
    let Some(handler_path) = native.output_path else {
        return Ok(ServerBuildOutput {
            source: native.source,
            output_path: None,
            handler_path: None,
            diagnostics: native.diagnostics,
            warnings: native.warnings,
        });
    };

    let server_dir = server_output_dir_for(source_path);
    std::fs::create_dir_all(&server_dir)?;
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("program");
    let source_rs = server_dir.join("src").join("main.rs");
    let output_path = server_binary_path_for(&server_dir, stem);
    std::fs::create_dir_all(source_rs.parent().expect("server source dir"))?;
    // A program with routes and an `identity` block signs people in through
    // its runner.
    let signs_in = signs_in(&native.server_routes, &native.source);
    // A program whose `identity` block declares `delegation: up_to` lets a
    // person grant an assistant some of their actions (`/__delegations`).
    let grants = signs_in && crate::declared_identity(&native.source).is_some_and(|identity| identity.delegation.is_some());
    // A program with routes and tables has its runner check the tables
    // before the server listens, as `corvid serve` does.
    // The script that sends a page's forms, written from the program's
    // contract as `corvid serve` writes it, so both send the same bytes.
    let config = load_corvid_config_for(source_path);
    // The contract says when it was made, as `corvid serve`'s does: at the
    // build, `SOURCE_DATE_EPOCH` when it is set.
    let generated_at = crate::contract_generated_at().map_err(anyhow::Error::msg)?;
    let (contract, plan) = match crate::compile_to_application_contract_and_plan(&native.source, &source_path.display().to_string(), &generated_at, config.as_ref()) {
        Ok(contract_and_plan) => contract_and_plan,
        Err(diagnostics) => {
            return Ok(ServerBuildOutput { source: native.source, output_path: None, handler_path: None, diagnostics, warnings: native.warnings });
        }
    };
    // An action offered to assistants is reached at `POST /mcp`, as under
    // `corvid serve`.
    let assistants = !corvid_abi::assistant_tools::offered(&contract).is_empty();
    let forms_script = crate::forms_script::forms_script_for(&contract);
    // The OpenAPI document, made from the same contract by the function
    // `corvid serve` serves its own from, at the same address.
    let openapi = serde_json::to_string(&corvid_abi::openapi::emit_openapi(&contract))?;
    // The contract, at the source's declared prices, with the plan that
    // priced it: the server's runner prices it with its runtime when the
    // server starts, as `corvid serve` prices its own.
    let contract_asked = serde_json::to_string(&serde_json::json!({ "contract": &contract, "plan": &plan }))?;
    // The live socket, for a program with a `live` route, with the live
    // client's modules written from the same contract.
    let live = live_socket_render::LiveSocket::of(&native.server_routes, &contract.live)?;
    // The form-controls scripts, as `corvid serve` chooses them: the
    // project's own compiled event scripts, by the one rule both servers
    // follow (`project_event_scripts`), embedded in the server from a copy
    // beside its source; or else the default one, unless the program
    // answers its address itself.
    let answers = |path: &str| native.server_routes.iter().any(|route| route.method.eq_ignore_ascii_case("GET") && route.path == path);
    let events = match crate::project_event_scripts::project_event_scripts(source_path, answers)? {
        Some(project) => {
            let assets = server_dir.join("assets");
            std::fs::create_dir_all(&assets)?;
            let mut scripts = Vec::new();
            for script in &project.scripts {
                let route = format!("/target/wasm/{}", script.name);
                if answers(&route) {
                    return Err(crate::refused::refused(crate::project_event_scripts::asset_route_taken(&route)));
                }
                let copy = assets.join(script.name);
                std::fs::write(&copy, &script.bytes)?;
                scripts.push((script.name, script.mime, server_render::ServedBytes::File(copy.canonicalize()?, corvid_runtime::asset_tag::digest(&script.bytes))));
            }
            let tag = |name: &str| project.bytes(name).map_or(String::new(), |bytes| corvid_runtime::page_forms::script_tag(name, bytes));
            server_render::ServedEventScripts { scripts, events_tag: tag("events.js"), quantity_tag: tag("events.quantity.js") }
        }
        None if answers("/target/wasm/events.js") => server_render::ServedEventScripts { scripts: Vec::new(), events_tag: String::new(), quantity_tag: String::new() },
        None => server_render::ServedEventScripts {
            scripts: vec![("events.js", "text/javascript; charset=utf-8", server_render::ServedBytes::Text(crate::FORM_CONTROLS_JS))],
            events_tag: corvid_runtime::page_forms::script_tag("events.js", crate::FORM_CONTROLS_JS.as_bytes()),
            quantity_tag: String::new(),
        },
    };
    // The script a page that streams loads is served at its own address,
    // which a route cannot take, as `corvid serve` refuses it.
    if answers(corvid_runtime::page_stream::SCRIPT_PATH) {
        anyhow::bail!("route path `{}` is reserved for the browser streaming module", corvid_runtime::page_stream::SCRIPT_PATH);
    }
    // The project's public assets, chosen by the rule `corvid serve` follows
    // (`corvid_runtime::web_assets`), embedded in the server from a copy
    // beside its source.
    let mut assets = Vec::new();
    if let Some(root) = corvid_runtime::web_assets::project_root(source_path) {
        let public = server_dir.join("public");
        for (name, mime) in corvid_runtime::web_assets::list(root)? {
            let route = format!("/assets/{name}");
            if answers(&route) {
                anyhow::bail!("GET {route} is already declared and cannot serve a public asset");
            }
            let bytes = std::fs::read(root.join("assets").join(&name))?;
            std::fs::create_dir_all(&public)?;
            let copy = public.join(&name);
            std::fs::write(&copy, &bytes)?;
            assets.push((name, mime, server_render::ServedBytes::File(copy.canonicalize()?, corvid_runtime::asset_tag::digest(&bytes))));
        }
    }
    // The server finds its handlers from where its own binary is, so it
    // starts from any directory.
    let handler_beside = path_from(&server_dir, &handler_path)?;
    let handler_digest = file_sha256(&handler_path)?;
    let handler_file = HandlerFile { beside: &handler_beside, digest: &handler_digest, built_for_tests: options.for_tests };
    std::fs::write(&source_rs, render_axum_server_source(&handler_file, &native.server_routes, signs_in, grants, assistants, native.checks_tables, native.checks_python, &forms_script, &openapi, &contract_asked, &events, live.as_ref(), &assets, &native.start_route_lines))?;
    let package = server_package_name(stem, &server_dir);
    std::fs::write(
        server_dir.join("Cargo.toml"),
        render_server_cargo_toml(&package, live.is_some()),
    )?;
    // The libraries at the versions Corvid ships, never the newest that day.
    std::fs::write(server_dir.join("Cargo.lock"), server_libraries::cargo_lock(&package, live.is_some()))?;

    let output = std::process::Command::new(server_build_cargo())
        .arg("build")
        .arg("--release")
        .arg("--locked")
        .arg("--message-format=json-render-diagnostics")
        .arg("--manifest-path")
        .arg(server_dir.join("Cargo.toml"))
        .args(&shared_build_folder)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|err| anyhow::anyhow!("{SERVER_BUILD_NEEDS_RUST} (cargo could not be started: {err})"))?;
    if !output.status.success() {
        return Err(anyhow::anyhow!(
            "server wrapper compilation failed with status {}", output.status
        ));
    }
    // Cargo reports the effective output path, including custom target directories
    // and target triples selected by the user's Cargo configuration.
    let built = output.stdout.split(|&byte| byte == b'\n').find_map(|line| {
        let message: serde_json::Value = serde_json::from_slice(line).ok()?;
        if message["reason"] == "compiler-artifact" && message["target"]["name"] == package {
            message["executable"].as_str().map(PathBuf::from)
        } else {
            None
        }
    }).ok_or_else(|| anyhow::anyhow!("Cargo did not report an executable for {package}"))?;
    corvid_codegen_cl::replaced_program::make_way_for(&output_path).map_err(anyhow::Error::msg)?;
    std::fs::copy(&built, &output_path).map_err(|err| {
        anyhow::anyhow!(
            "failed to copy server wrapper `{}` to `{}`: {err}",
            built.display(),
            output_path.display()
        )
    })?;
    shared_server_build::remove_what_was_compiled_for(&package, &server_dir.join("Cargo.toml"));

    Ok(ServerBuildOutput {
        source: native.source,
        output_path: Some(output_path),
        handler_path: Some(handler_path),
        diagnostics: Vec::new(),
        warnings: native.warnings,
    })
}


pub(super) fn build_frontend_bundle(
    source: &str,
    source_path: &Path,
    config: Option<&CorvidConfig>,
) -> Result<FrontendBundle, FrontendRefusal> {
    build_frontend_bundle_with_parser(source, source_path, config, parse_file)
}

fn build_frontend_bundle_with_parser(
    source: &str,
    source_path: &Path,
    config: Option<&CorvidConfig>,
    parser: fn(&[corvid_syntax::Token]) -> (corvid_ast::File, Vec<corvid_syntax::ParseError>),
) -> Result<FrontendBundle, FrontendRefusal> {
    let mut diagnostics = Vec::new();
    let tokens = match lex(source) {
        Ok(tokens) => tokens,
        Err(errs) => {
            diagnostics.extend(errs.into_iter().map(Diagnostic::from));
            return Err(FrontendRefusal { diagnostics, warnings: Vec::new() });
        }
    };
    let (file, parse_errs) = parser(&tokens);
    diagnostics.extend(parse_errs.into_iter().map(Diagnostic::from));
    let syntax_errors = diagnostics.len();
    let resolved = crate::modules::resolve_at_path(&file, source_path, &|_| None);
    diagnostics.extend(resolved.errors.iter().map(|e| Diagnostic::from_resolve(e, source)));
    let typechecked = typecheck_driver_file(&file, &resolved, source_path, config);
    diagnostics.extend(typechecked.diagnostics);
    diagnostics.extend(
        typechecked
            .result
            .checked
            .errors
            .iter()
            .cloned()
            .map(Diagnostic::from),
    );
    let warnings = program_warnings(&typechecked.result.checked, &diagnostics[..syntax_errors], source);
    if !diagnostics.is_empty() {
        return Err(FrontendRefusal { diagnostics, warnings });
    }
    let effect_decls = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Effect(effect) => Some(effect.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let effect_registry = EffectRegistry::from_decls_with_config(&effect_decls, config);
    let checked = typechecked.result.checked.clone();
    // What lowering has to say that is not an error joins the warnings, as
    // under `corvid check`.
    let (ir, notes) = match lower_driver_file_with_notes(&file, &resolved, &typechecked.result, Some(source_path), source, PythonFiles::Needed) {
        Ok(lowered) => lowered,
        Err(diagnostics) => return Err(FrontendRefusal { diagnostics, warnings }),
    };
    let warnings = warnings.into_iter().chain(notes).collect();
    Ok(FrontendBundle {
        modules: typechecked.result.modules,
        source: source.to_string(),
        file,
        resolved,
        checked,
        ir,
        effect_registry,
        warnings,
    })
}

pub(super) fn native_output_dir_for(source_path: &Path) -> PathBuf {
    let mut ancestor: Option<&Path> = source_path.parent();
    while let Some(dir) = ancestor {
        if dir.file_name().map(|n| n == "src").unwrap_or(false) {
            if let Some(project_root) = dir.parent() {
                return project_root.join("target").join("bin");
            }
        }
        ancestor = dir.parent();
    }
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join("target").join("bin")
}

pub(super) fn target_output_dir_for(source_path: &Path, target: BuildTarget) -> PathBuf {
    match target {
        BuildTarget::Native => native_output_dir_for(source_path),
        BuildTarget::Cdylib | BuildTarget::Staticlib => {
            let mut ancestor: Option<&Path> = source_path.parent();
            while let Some(dir) = ancestor {
                if dir.file_name().map(|n| n == "src").unwrap_or(false) {
                    if let Some(project_root) = dir.parent() {
                        return project_root.join("target").join("release");
                    }
                }
                ancestor = dir.parent();
            }
            let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
            parent.join("target").join("release")
        }
    }
}

/// The SHA-256 of `path`'s bytes, read a piece at a time: a route runner is
/// large, and is never held in memory whole.
fn file_sha256(path: &Path) -> anyhow::Result<[u8; 32]> {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    std::fs::File::open(path)
        .and_then(|mut file| std::io::copy(&mut file, &mut hasher))
        .map_err(|e| anyhow::anyhow!("cannot read `{}`: {e}", path.display()))?;
    Ok(hasher.finalize().into())
}

/// The path from directory `from` to `to`, both as they are on disk, so a
/// server can find its handlers from its own folder.
fn path_from(from: &Path, to: &Path) -> anyhow::Result<PathBuf> {
    let from = from.canonicalize()?;
    let to = to.canonicalize()?;
    let shared = from.components().zip(to.components()).take_while(|(a, b)| a == b).count();
    let mut path = PathBuf::new();
    for _ in from.components().skip(shared) {
        path.push("..");
    }
    for part in to.components().skip(shared) {
        path.push(part);
    }
    Ok(path)
}

pub(super) fn server_output_dir_for(source_path: &Path) -> PathBuf {
    let mut ancestor: Option<&Path> = source_path.parent();
    while let Some(dir) = ancestor {
        if dir.file_name().map(|n| n == "src").unwrap_or(false) {
            if let Some(project_root) = dir.parent() {
                return project_root.join("target").join("server");
            }
        }
        ancestor = dir.parent();
    }
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join("target").join("server")
}


pub fn wasm_output_dir_for(source_path: &Path) -> PathBuf {
    let mut ancestor: Option<&Path> = source_path.parent();
    while let Some(dir) = ancestor {
        if dir.file_name().map(|n| n == "src").unwrap_or(false) {
            if let Some(project_root) = dir.parent() {
                return project_root.join("target").join("wasm");
            }
        }
        ancestor = dir.parent();
    }
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join("target").join("wasm")
}


/// Put the project's `corvid.toml` beside a native binary, the one place
/// the binary reads its configuration (config location CL-2), so a built
/// program charges the prices it was built with wherever it is started. A
/// project without one leaves no file there, so an earlier build's copy is
/// never read after the project dropped it.
fn carry_config_beside(source_path: &Path, binary: &Path) -> anyhow::Result<()> {
    settings_to_carry(source_path)?.put_beside(binary)
}

/// The project's `corvid.toml`, read once, as a build carries it: the
/// program records its SHA-256 and holds the file beside it to that when
/// it starts (`corvid_runtime::ffi_bridge::build_mark`), and these bytes
/// are what is put there. A project file that does not parse is refused,
/// never taken for no file, which would remove the copy beside the binary.
struct SettingsToCarry(Option<(PathBuf, Vec<u8>)>);

fn settings_to_carry(source_path: &Path) -> anyhow::Result<SettingsToCarry> {
    match crate::config_loader::project_config_for(source_path)? {
        Some((project_file, _)) => {
            let bytes = std::fs::read(&project_file).map_err(|error| anyhow::anyhow!("read `{}`: {error}", project_file.display()))?;
            Ok(SettingsToCarry(Some((project_file, bytes))))
        }
        None => Ok(SettingsToCarry(None)),
    }
}

impl SettingsToCarry {
    /// What the program records of them.
    fn recorded(&self) -> corvid_codegen_cl::CarriedSettings {
        match &self.0 {
            Some((_, bytes)) => corvid_codegen_cl::CarriedSettings::file(&corvid_runtime::python_calls::sha256_hex(bytes)),
            None => corvid_codegen_cl::CarriedSettings::NoFile,
        }
    }

    /// Put them beside `binary`, or remove a file an earlier build left
    /// there when the project has none.
    fn put_beside(&self, binary: &Path) -> anyhow::Result<()> {
        let Some(dir) = binary.parent() else { return Ok(()) };
        let beside = dir.join("corvid.toml");
        match &self.0 {
            Some((project_file, bytes)) => std::fs::write(&beside, bytes)
                .map_err(|error| anyhow::anyhow!("copy `{}` beside the binary: {error}", project_file.display())),
            None if beside.exists() => std::fs::remove_file(&beside)
                .map_err(|error| anyhow::anyhow!("remove the stale `{}`: {error}", beside.display())),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod carried_config_tests {
    use super::carry_config_beside;

    /// A program with several agents and none named `main` cannot be built
    /// into a program that starts. The build says so in one plain sentence
    /// and lists the program's own agents: not those of a module it
    /// imports. It listed every agent, behind the words "native codegen
    /// does not yet support".
    #[test]
    fn a_build_with_no_main_lists_only_the_programs_own_agents() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(
            project.path().join("helpers.cor"),
            "public agent doubled(n: Int) -> Int:\n    return n + n\n\npublic agent tripled(n: Int) -> Int:\n    return n + n + n\n",
        )
        .unwrap();
        let source = project.path().join("sums.cor");
        std::fs::write(
            &source,
            "import \"./helpers\" as h\n\nagent first() -> Int:\n    return h.doubled(1)\n\nagent second() -> Int:\n    return h.tripled(1)\n",
        )
        .unwrap();
        let said = match super::build_native_to_disk(&source, &[]) {
            Ok(output) => panic!("a program with no `main` was built: {:?}", output.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()),
            Err(error) => error.to_string(),
        };
        assert_eq!(
            said,
            "this program has several agents and none is named `main`, so a built program has no agent to start with. Name one of them `main`. Its agents: first, second"
        );
    }

    /// What a plain build of `program` says when it stops.
    fn a_plain_build_says(program: &str) -> (std::path::PathBuf, String) {
        let project = tempfile::tempdir().unwrap();
        let source = project.path().join("desk.cor");
        std::fs::write(&source, program).unwrap();
        let said = match super::build_native_to_disk(&source, &[]) {
            Ok(output) => panic!("a program with no `main` was built: {:?}", output.diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()),
            Err(error) => error.to_string(),
        };
        (source, said)
    }

    /// A person who wrote a server and built it with a plain `corvid build`
    /// was told to name an agent `main`, and their calcs and actions were
    /// listed as agents. The build they want is the server's, so the
    /// message gives that line, and names only agents as agents.
    #[test]
    fn a_plain_build_of_a_server_program_gives_the_server_build_line() {
        let (source, said) = a_plain_build_says(
            "calc doubled(n: Int) -> Int:\n    return n + n\n\nagent greeting() -> String:\n    return \"hello\"\n\nagent farewell() -> String:\n    return \"goodbye\"\n\naction count(n: Int) -> Int requires anyone:\n    return doubled(n)\n\ntraces: none\n\nserver desk:\n    route GET \"/\" -> json String:\n        return greeting()\n",
        );
        assert_eq!(
            said,
            format!(
                "this program declares a server. Build the server with:\n    corvid build {} --target server\nA plain `corvid build` makes a program that starts with an agent named `main`, and this program has none. Its agents: greeting, farewell",
                source.display()
            )
        );
    }

    /// A program with actions and no `server` block is served by a built
    /// server too, so it is given the same line.
    #[test]
    fn a_plain_build_of_a_program_with_only_actions_gives_the_server_build_line() {
        let (source, said) = a_plain_build_says(
            "calc doubled(n: Int) -> Int:\n    return n + n\n\naction count(n: Int) -> Int requires anyone:\n    return doubled(n)\n\naction recount(n: Int) -> Int requires anyone:\n    return doubled(n)\n",
        );
        assert_eq!(
            said,
            format!(
                "this program declares actions, which a server serves. Build the server with:\n    corvid build {} --target server\nA plain `corvid build` makes a program that starts with an agent named `main`, and this program has none.",
                source.display()
            )
        );
    }

    /// A calc is not an agent: a program with no server is told its agents,
    /// and its calcs are not among them.
    #[test]
    fn a_build_with_no_main_does_not_call_a_calc_an_agent() {
        let (_, said) = a_plain_build_says(
            "calc doubled(n: Int) -> Int:\n    return n + n\n\nagent first() -> Int:\n    return doubled(1)\n\nagent second() -> Int:\n    return doubled(2)\n",
        );
        assert_eq!(
            said,
            "this program has several agents and none is named `main`, so a built program has no agent to start with. Name one of them `main`. Its agents: first, second"
        );
    }

    #[test]
    fn the_projects_config_travels_beside_the_binary_and_a_dropped_one_is_removed() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("src")).unwrap();
        let source = project.path().join("src").join("main.cor");
        std::fs::write(&source, "agent main() -> Int:\n    return 1\n").unwrap();
        std::fs::write(project.path().join("corvid.toml"), "[llm]\n").unwrap();
        let bin = project.path().join("target").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let binary = bin.join("main");

        carry_config_beside(&source, &binary).unwrap();
        assert_eq!(std::fs::read_to_string(bin.join("corvid.toml")).unwrap(), "[llm]\n");

        std::fs::remove_file(project.path().join("corvid.toml")).unwrap();
        carry_config_beside(&source, &binary).unwrap();
        assert!(!bin.join("corvid.toml").exists(), "a dropped project config leaves no stale copy");
    }
}

#[cfg(test)]
mod path_from_tests {
    use super::path_from;
    use std::path::Path;

    /// A server finds its handlers from its own folder: `../bin/<name>`
    /// from `target/server`, however the build named the program.
    #[test]
    fn the_handlers_are_named_from_the_servers_folder() {
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("target").join("server");
        let bin = dir.path().join("target").join("bin");
        std::fs::create_dir_all(&server).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("main"), b"").unwrap();
        assert_eq!(path_from(&server, &bin.join("main")).unwrap(), Path::new("..").join("bin").join("main"));
    }
}

#[cfg(all(test, unix))]
mod toolchain_status_tests {
    use super::{toolchain_status_of, SERVER_BUILD_NEEDS_RUST};
    use std::os::unix::fs::PermissionsExt;

    /// A cargo that runs and fails, as rustup's does with no toolchain
    /// chosen for this home folder, is there: it is not called missing,
    /// and its own words are passed on.
    #[test]
    fn a_cargo_without_a_toolchain_is_not_called_missing() {
        let dir = tempfile::tempdir().unwrap();
        let cargo = dir.path().join("cargo");
        std::fs::write(&cargo, "#!/bin/sh\necho \"error: rustup could not choose a version of cargo to run, because one wasn't specified explicitly, and no default is configured.\" >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        let refused = toolchain_status_of(cargo.as_os_str()).unwrap_err().to_string();
        assert!(!refused.contains("which is not installed here"), "{refused}");
        assert!(refused.contains("cargo is installed here but did not run"), "{refused}");
        assert!(refused.ends_with("`cargo --version` said: error: rustup could not choose a version of cargo to run, because one wasn't specified explicitly, and no default is configured."), "{refused}");
    }

    /// A cargo that is not there is not installed.
    #[test]
    fn a_missing_cargo_is_called_missing() {
        let dir = tempfile::tempdir().unwrap();
        let refused = toolchain_status_of(dir.path().join("cargo").as_os_str()).unwrap_err();
        assert_eq!(refused, super::ServerToolchainMissing::NotInstalled);
        assert_eq!(refused.to_string(), SERVER_BUILD_NEEDS_RUST);
    }
}
