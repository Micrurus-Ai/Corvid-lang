//! Pipeline orchestration: parse → resolve → typecheck → lower → codegen.
//!
//! Driver is the CLI's library. The `corvid` binary thinly wraps these
//! functions. Kept small so it's easy to embed elsewhere (IDE, LSP, tests).
//!
//! See `ARCHITECTURE.md` §4.

pub mod add_dimension;
pub mod agent_graph;
pub mod adversarial;
pub mod approver;
pub mod approve_reach;
pub mod start_routes;
pub mod connector_startup;
pub mod contract_closure;
mod contract_time;
pub use contract_time::{contract_generated_at, SOURCE_DATE_EPOCH};
pub mod effect_diff;
pub mod forms_script;
pub mod live_script;
pub mod project_event_scripts;
pub mod meta_verify;
mod dimension_artifact;
mod dimension_registry;
pub mod mcp_codegen;
pub mod modules;
pub mod public_failure;
pub mod refused;
pub mod request_limits;
pub use corvid_codegen_wasm::FORM_CONTROLS_JS;
/// Whether native builds can link on this machine; the same discovery the
/// link step uses, so `corvid doctor` cannot disagree with `corvid build`.
pub use corvid_codegen_cl::host_compiler::native_linker_status;
pub mod skills;
pub mod proof_replay;
mod import_integrity;
mod package_conflicts;
mod package_cache;
mod package_lock;
pub use package_lock::{installed_component_source, locked_artifact_paths};
mod package_manifest;
mod package_metadata;
mod package_policy;
mod package_registry;
mod package_version;
mod native_ability;
mod run_engine;
mod native_cache;
mod standard_tools;
mod render;
pub mod spec_check;
pub mod spec_site;
pub mod callers;
pub mod change_impact;
pub mod declaration_text;
pub mod program_requirements;
pub mod run_error;
mod table_schema;
pub mod tables_at_start;
pub use table_schema::{declared_databases, declared_schemas, program_tables, sealed_tables, table_schemas, DeclaredDatabase};
pub use program_requirements::{program_requirements, NeededWhen, ProgramRequirements, RequiredVariable, VariableReader};

pub use add_dimension::{
    add_dimension as install_dimension, add_dimension_with_registry as install_dimension_with_registry,
    AddDimensionOutcome,
};
pub use adversarial::{
    file_github_issues_for_escapes, render_adversarial_prompt, render_adversarial_report,
    run_adversarial_suite, AdversarialAttempt, AdversarialCategory, AdversarialIssueOutcome,
    AdversarialOutcome, AdversarialReport, AdversarialVerdict,
};
pub use package_registry::{
    add_package, publish_package, remove_package, update_package, AddPackageOutcome,
    PackageMutationOutcome, PublishPackageOptions, PublishPackageOutcome,
    RegistryVerificationFailure, RegistryVerificationReport, verify_registry_contract,
};
pub use package_conflicts::{
    render_package_conflict_report, verify_package_lock, PackageConflictFailure,
    PackageConflictKind, PackageConflictReport,
};
pub use package_metadata::{
    package_metadata_from_source, render_package_metadata_markdown, PackageMetadata,
};
pub use approver::{simulate_approver, verify_approver_source};
pub use connector_startup::{
    check_connector_startup, connector_secret_names, ConnectorRuntimeContext,
    ConnectorStartupError,
};
pub use contract_closure::{
    check_contract_closure, ClosureGap, RuntimeCapabilities,
    GUARANTEE_ID_CONTRACT_RUNTIME_CLOSURE,
};
pub use modules::{
    build_module_resolution, inspect_import_semantics, render_import_semantic_summaries, resolve_at_path,
    summarize_module_file, ModuleLoadError, NamedModuleSemanticSummary,
};
pub use effect_diff::{
    diff_snapshots, render_effect_diff, snapshot_revision, AgentDiff, AgentSnapshot,
    DimensionChange, EffectDiff, RevisionSnapshot,
};
pub use meta_verify::{
    render_meta_report, verify_counterexample_corpus, Counterexample, MetaKind, MetaVerdict, CORPUS,
};
pub use native_ability::{native_ability, native_ability_with_tools, native_refusals_in_words, NativeRefusal, NotNativeReason};
pub use run_engine::REPORT_AT;
pub use render::{render_all_pretty, render_all_pretty_warnings, render_pretty, show_warnings};
pub use spec_check::{
    extract_spec_examples, render_spec_report, verify_spec_examples, Expectation, SpecExample,
    SpecVerdict, VerdictKind,
};
pub use dimension_artifact::{
    canonical_payload_for_artifact as dimension_artifact_payload,
    verify_dimension_artifact, DimensionArtifactReport,
};
pub use spec_site::{
    build_spec_site, render_spec_site_report, SpecSitePage, SpecSiteReport,
};

// Re-export the runtime + interpreter surface so consumers (CLI, demo
// runner binaries, embedding hosts) only need to depend on the driver.
pub use corvid_runtime::{
    fresh_run_id, load_dotenv_walking, AnthropicAdapter, ApprovalDecision, ApprovalRequest,
    Approver, EnvVarMockAdapter, MockAdapter, OllamaAdapter, OpenAiAdapter, ProgrammaticApprover,
    RedactionSet, Runtime, RuntimeBuilder, RuntimeError, StdinApprover, ToolHandler, ToolRegistry,
    Tracer,
};
pub use corvid_vm::{build_struct, run_agent_reading_written_rows, WrittenKeys, InterpError, InterpErrorKind, ListValue, StructValue, Value};

use std::path::Path;

use corvid_ir::IrFile;
pub use corvid_types::{Verdict as LawVerdict, DEFAULT_SAMPLES};


mod build;
mod config_loader;
mod diagnostic;
pub mod error_reference;
mod law;
mod pipeline;
mod replay;
mod replay_job;
mod run;
mod scaffold;
pub mod eval_baseline;
mod eval_runner;
mod test_runner;
mod trace_fresh;
/// The tools a host must implement for a program (worker tools WT-2).
pub use corvid_codegen_cl::host_tools::host_tool_names;
pub use config_loader::{load_corvid_config_for, load_corvid_config_with_path_for, project_config_for, unreadable_config_for, UnreadableConfig};
pub use pipeline::{
    compile, compile_to_abi_with_config, compile_to_application_contract_and_plan, compile_to_application_contract_priced, compile_to_application_contract_with_config,
    compile_to_ir, compile_to_ir_with_config,
    analyze_with_config_at_path, analyze_with_open_sources, compile_checked_at_path, compile_to_ir_with_config_at_path, compile_with_config,
    compile_program_at_path, compile_to_ir_for_replay_at_path, python_files_imported_by, python_project_root, CompileResult, CompiledProgram,
};
pub(crate) use pipeline::{lower_driver_file_with_notes, program_warnings, typecheck_driver_file, PythonFiles};
pub use replay::{
    configure_replay_mode, replay_runtime_builder, run_replay_from_source, run_replay_from_source_with_builder,
    run_replay_from_source_with_builder_async, ReplayMode, ReplayOutcome,
};
pub use replay_job::replay_job_from_source;
pub use trace_fresh::run_fresh_from_source_async;
pub use build::{
    build_catalog_descriptor_for_source, build_job_runner_to_disk, declared_tables, build_native_to_disk, build_target_to_disk, build_target_to_disk_with,
    build_server_to_disk, server_build_toolchain_status, ServerToolchainMissing, SERVER_BUILD_CARGO_FAILED, SERVER_BUILD_NEEDS_RUST, build_wasm_to_disk, build_wasm_with_component_locations, component_location, wasm_output_dir_for, AbiBuildOutput,
    BuildTarget, NativeBuildOutput, ServerBuildOutput, SigningRequest, TargetBuildOutput,
    WasmBuildOutput, PythonNeeds, undeclared_python, NativeBuildOptions, build_native_to_disk_with, build_job_runner_to_disk_with, build_server_to_disk_with,
};
pub use diagnostic::{summarize_diagnostics, Diagnostic};
pub use law::{
    render_dimension_verification_report, render_law_check_report, run_dimension_verification,
    run_law_checks, DimensionVerificationReport,
};
pub use proof_replay::{replay_dimension_proof, ProofReplayResult, ProofReplayStatus};
pub use run::{
    answers_dir_for, apply_env_llm_wiring, apply_model_wiring, apply_project_config, apply_project_policies, build_or_get_cached_native, build_or_get_cached_native_for_tests, interpreter_runtime, load_run_environment, load_http_egress_policy, load_http_trust, load_io_tool_policy, load_rag_embedder, load_mcp_servers, load_recorded_answers, prepare_built_program, run_native, run_showing_engine, run_with_target, source_for_trace, trace_dir_for,
    BuiltProgramStart, CachedNativeBinary, PrepareBuiltProgramError, RunError, RunTarget,
};
pub use scaffold::{
    find_std_source, refresh_vendored_std, scaffold_new, scaffold_new_in,
    scaffold_new_with_python, vendor_std, vendor_std_from, StdRefreshReport, VendorOutcome,
};
pub use eval_runner::{
    default_eval_options, render_eval_report, run_evals_at_path, run_evals_at_path_with_options,
    CorvidEvalReport, EvalRunnerError,
};
pub use test_runner::{
    render_test_report, run_checks_at_path, run_checks_at_path_only, run_tests_at_path, run_tests_at_path_with_options,
    test_options, BaselineOutcome, CorvidTestReport, OnlyRun, TestRunnerError,
};






/// Compile a `.cor` file and run the chosen agent against `runtime`.
///
/// `agent` selects which agent to invoke. Pass `None` to run the file's
/// only agent (errors if there's more than one). `args` are passed as
/// the agent's parameters; pass an empty vec for parameter-less agents.
pub async fn run_with_runtime(
    path: &Path,
    agent: Option<&str>,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<Value, RunError> {
    let source = std::fs::read_to_string(path).map_err(|e| RunError::Io {
        path: path.to_path_buf(),
        error: e,
    })?;
    let config = load_corvid_config_for(path);
    let ir = compile_to_ir_with_config_at_path(&source, path, config.as_ref())
        .map_err(RunError::Compile)?;
    run_ir_with_runtime(&ir, agent, args, runtime).await
}

/// The names a message offers: [`IrFile::own_agent_names`]. Any agent can
/// still be named.
fn own_agents(ir: &IrFile) -> Vec<String> {
    ir.own_agent_names()
}

/// Like `run_with_runtime`, but takes already-lowered IR. Useful for
/// embedding hosts that compile once and run many times.
pub async fn run_ir_with_runtime(
    ir: &IrFile,
    agent: Option<&str>,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<Value, RunError> {
    run_ir_answering_page(ir, agent, args, runtime).await.map(|(value, _)| value)
}

/// [`run_ir_with_runtime`], with the refusal a route's page was returned
/// with (`return status 422 <page>`), when it was returned with one.
pub async fn run_ir_answering_page(
    ir: &IrFile,
    agent: Option<&str>,
    args: Vec<Value>,
    runtime: &Runtime,
) -> Result<(Value, Option<u16>), RunError> {
    if ir.agents.is_empty() {
        return Err(RunError::NoAgents);
    }
    let chosen = match agent {
        Some(name) => match ir.agents.iter().find(|a| a.name == name) {
            Some(named) => named,
            None => return Err(RunError::UnknownAgent { name: name.to_string(), available: own_agents(ir) }),
        },
        // The agent a built program starts with too: the only one, or
        // `main`. It is run as found, never looked up again by its name,
        // which an imported module's agent may share.
        None => match ir.entry_agent() {
            Some(entry) => entry,
            None => {
                return Err(RunError::AmbiguousAgent {
                    said: ir.no_entry_agent_sentence(None, corvid_ir::StartedBy::Run).unwrap_or_default(),
                })
            }
        },
    };
    if agent.is_none() && chosen.return_ty.mentions_secret() {
        return Err(RunError::EntryReturnsSecret { agent: chosen.name.clone() });
    }
    if args.is_empty() && !chosen.params.is_empty() {
        return Err(RunError::NeedsArgs {
            agent: chosen.name.clone(),
            params: chosen.params.iter().map(|param| param.name.clone()).collect(),
        });
    }
    corvid_vm::run_agent_answering_page(ir, &chosen.name, args, runtime)
        .await
        .map_err(RunError::Interp)
}

#[cfg(test)]
mod tests;

/// Extract the declared `identity` block from the source, if any. The
/// identity block is a static auth-configuration surface that is not
/// lowered into IR (slice 51g), so `corvid serve` reads it straight from
/// the AST to build its login surface (slice 52e), and a server build reads
/// it for its signed-in routes (native callers NC-2). The source already
/// compiled to IR, so a parse here does not re-surface errors.
pub fn declared_identity(source: &str) -> Option<corvid_ast::IdentityDecl> {
    let tokens = corvid_syntax::lex(source).ok()?;
    let (file, _perr) = corvid_syntax::parse_file(&tokens);
    file.decls.iter().find_map(|decl| match decl {
        corvid_ast::Decl::Identity(identity) => Some(identity.clone()),
        _ => None,
    })
}
