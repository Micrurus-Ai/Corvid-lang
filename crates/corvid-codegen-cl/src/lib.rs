//! Cranelift-based native codegen for Corvid.
//!
//! AOT-first: IR → relocatable object file → system linker →
//! `target/bin/<stem>[.exe]`. No JIT detour. The interpreter in
//! `corvid-vm` remains the oracle — the parity harness
//! (`tests/parity.rs`) runs every fixture through both tiers and
//! asserts identical results.
//!
//! Overflow policy: every `Int` arithmetic op uses Cranelift's
//! `sadd_overflow` / `ssub_overflow` / `smul_overflow` and branches to
//! a runtime handler (`corvid_runtime_overflow`, linked from the C
//! shim) on overflow. Division and modulo also trap on a zero divisor.
//! This matches the interpreter's `Arithmetic("integer overflow")`
//! semantics byte-for-byte.
//!
//! See `ARCHITECTURE.md` §4 (pipeline).

#![forbid(unsafe_code)]
// A merge that leaves a match arm twice fails to build, not only warns.
#![deny(unreachable_patterns)]

pub mod host_tools;
pub mod streaming_agent;
pub mod job_runner_program;
pub mod route_runner;
pub mod bytes_methods;
pub mod tensor_methods;
pub mod prompt_support;
pub mod prompt_functions_support;
pub use bytes_methods::is_native_bytes_method;
pub mod cdylib;
pub mod dataflow;
pub mod currency_methods;
pub use currency_methods::is_native_currency_method;
pub mod decimal_methods;
pub use decimal_methods::is_native_decimal_method;
pub mod dup_drop;
pub mod grounded_number;
pub mod grounded_use;
pub use grounded_use::{GroundedUse, WrittenIn};
pub mod untrusted;
pub use untrusted::untainted_operation;
pub use grounded_number::{grounded_operator, grounded_scalar, unsupported_grounded_number_use, unsupported_grounded_number_uses};
pub mod grounded_option;
pub use grounded_option::{grounded_option, unsupported_grounded_option_use, unsupported_grounded_option_uses};
mod list_transform_loop;
mod shown_rows;
mod rule_rounds;
pub mod outage_lift;
pub mod outage_plan;
pub mod route_lift;
pub mod destructure_lets;
pub mod errors;
pub mod latency_rc;
pub mod host_compiler;
pub mod link;
pub mod replaced_program;
pub mod lowering;
pub mod module;
pub mod ownership;
pub mod pair_elim;
pub mod result_match;
pub(crate) mod runtime_staticlib;
pub mod text_scalar;
pub mod time_methods;
pub use time_methods::is_native_time_method;

mod assignment;
pub use assignment::{native_indexed_assignment, native_list_append, native_list_slice, native_list_sort, native_local_compound, native_record_assignment};

pub use lowering::{native_form_call, native_declared_call_types, native_json_encodable_type, native_to_json_type, native_prompt_argument_type, native_prompt_reply_type, native_public_json_type, native_runtime_call_types};
pub use lowering::{is_native_option_type_for, is_native_value_type_for, is_refcounted_type_for, NativeTypeQuestion};
mod conflict_record;
mod ranked_record;
mod failure_record;
mod imported_record;
mod json_error_record;
mod response_record;
mod upload_record;
mod route_parameter_record;
mod regex_match_record;
mod model_outputs_record;
mod text_chunk_record;
mod refused_record;
mod mixed_place;
mod scalar_compound;
pub mod retyped_locals;
pub use scalar_compound::{native_field_compound, native_scalar_compound};
mod map_support;
mod native_tables;
pub mod native_program;
mod written_types;
pub use native_program::{rewrite_types, rewritten_for_native, NativeProgram};
pub use written_types::WrittenTypes;
pub use map_support::{grounded_map_read, native_map_refusal, native_map_remove, native_string_map, native_string_map_lookup};
pub mod scope_reduce;
pub mod staticlib_discovery;
pub mod target;
pub mod text_methods;
pub use text_methods::native_text_method;

pub use errors::{CodegenError, CodegenErrorKind};
pub use target::BuildTarget;

use corvid_ir::IrFile;
use cranelift_module::{DataDescription, Linkage, Module};
use std::path::{Path, PathBuf};

/// What a build was made for. A build for tests marks what it makes, and
/// only what carries the mark honours a test switch
/// (`corvid_runtime::test_switches`); a plain build is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuiltFor {
    /// `corvid build --for-tests`.
    pub tests: bool,
    /// What is built is started only by a command that says which test
    /// switches are on itself (`corvid run`'s own binary), so it keeps
    /// that line to itself, as a server's runners do.
    pub started_by_one_that_says_the_line: bool,
    /// The settings file the build put beside what it makes, which what it
    /// makes holds itself to when it starts.
    pub settings: CarriedSettings,
    /// The entry program of a built server whose program has no routes
    /// and no actions: it answers the server's ready and contract checks
    /// where it starts, and never runs its entry agent for one.
    pub answers_server_checks: bool,
}

/// The `corvid.toml` a build put beside a program, recorded in the
/// program, so a later build that replaces the file is not read as this
/// program's settings: its prices count its budget
/// (`corvid_runtime::ffi_bridge::build_mark`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CarriedSettings {
    /// Nothing is recorded or checked: a library, or a binary that a
    /// command builds and runs at once.
    #[default]
    Unchecked,
    /// The project had no `corvid.toml`, so none is beside the program.
    NoFile,
    /// The SHA-256 of the file, in lowercase hex.
    File([u8; 64]),
}

impl CarriedSettings {
    /// The file whose SHA-256 is `hex`, as `sha256_hex` writes it.
    pub fn file(hex: &str) -> Self {
        let mut held = [0u8; 64];
        held.copy_from_slice(&hex.as_bytes()[..64]);
        Self::File(held)
    }

    /// What the program is told at its start, or nothing to check.
    pub(crate) fn recorded(&self) -> Option<String> {
        match self {
            Self::Unchecked => None,
            Self::NoFile => Some(String::new()),
            Self::File(hex) => Some(String::from_utf8_lossy(hex).into_owned()),
        }
    }
}

impl BuiltFor {
    /// A build for tests, for a test that calls a build function
    /// directly. Nothing in the environment asks for one.
    pub fn for_tests() -> Self {
        Self { tests: true, ..Self::default() }
    }
}

/// The tables a built program checks before it starts, every one the
/// program declares, and what the migrations beside it must hold: the same
/// facts a built server and a job runner check (`corvid_runtime::tables`).
#[derive(Clone, Copy, Debug)]
pub struct StartTables<'a> {
    pub checked: &'a [corvid_runtime::tables::DeclaredTable],
    pub declared: &'a corvid_runtime::tables::DeclaredSchemas,
}

/// What a compiled object's `main` runs, if it has one.
#[derive(Clone, Copy, Debug)]
pub enum ObjectEntry<'a> {
    /// No `main`: a library, called through its exported agents, which
    /// checks these tables at its first call when it has any.
    Library(Option<StartTables<'a>>),
    /// A `main` that runs this agent with its command-line arguments,
    /// after checking these tables, as `corvid run` does, when it has any.
    Agent(&'a str, Option<StartTables<'a>>),
    /// A `main` that runs whichever agent its durable job names, with the
    /// job's arguments (native durable jobs ND-2), after checking these
    /// tables, every one the program declares, as `corvid jobs run` does.
    JobRunner(&'a [corvid_runtime::tables::DeclaredTable], &'a corvid_runtime::tables::DeclaredSchemas),
    /// A `main` that runs the route its server matched, with the request's
    /// path and query (native route handlers NR-1), and the program's
    /// `identity` facts its signed-in routes are checked by (native callers
    /// NC-2).
    RouteRunner(&'a route_runner::RunnerFacts),
}

/// Compile `ir` to a relocatable object file at `object_path`. If
/// `entry_agent_name` is provided, the object exports a `corvid_entry`
/// trampoline symbol pointing at that agent — the C shim's link target.
pub fn compile_to_object(
    ir: &IrFile,
    module_name: &str,
    object_path: &Path,
    entry_agent_name: Option<&str>,
    embedded_descriptor: Option<&[u8]>,
    embedded_attestation: Option<&[u8]>,
    // True for library targets (cdylib/staticlib): tool calls dispatch
    // through the runtime registry so the binary links without the
    // host's tools. False for native binaries (linked tool wrappers).
    tools_via_registry: bool,
) -> Result<(), CodegenError> {
    let entry = match entry_agent_name {
        Some(name) => ObjectEntry::Agent(name, None),
        None => ObjectEntry::Library(None),
    };
    compile_object(ir, module_name, object_path, entry, embedded_descriptor, embedded_attestation, tools_via_registry, BuiltFor::default())
}

/// [`compile_to_object`] for any [`ObjectEntry`].
fn compile_object(
    ir: &IrFile,
    module_name: &str,
    object_path: &Path,
    entry: ObjectEntry<'_>,
    embedded_descriptor: Option<&[u8]>,
    embedded_attestation: Option<&[u8]>,
    tools_via_registry: bool,
    built_for: BuiltFor,
) -> Result<(), CodegenError> {
    // A job runner runs the agents the program declares, as the
    // interpreter's executor sees them: its table is read from the program
    // as checked, and the agents it leaves out (WT-3) are then removed.
    let job_runner_table = match entry {
        ObjectEntry::JobRunner(checked_tables, declared_schemas) => {
            Some(lowering::job_runner::runner_table(ir, &job_runner_program::job_runner_exclusions(ir), checked_tables, declared_schemas))
        }
        _ => None,
    };
    let runner_program = job_runner_table.as_ref().map(|_| job_runner_program::job_runner_program(ir));
    let route_runner = match entry {
        ObjectEntry::RouteRunner(facts) => Some((
            route_runner::runner_routes(ir).map_err(|refused| {
                CodegenError::not_supported(format!("the built server cannot serve these routes yet: {}", refused.iter().map(|refusal| refusal.reason.as_str()).collect::<Vec<_>>().join("; ")), span_zero())
            })?,
            facts,
        )),
        _ => None,
    };
    let ir = runner_program.as_ref().unwrap_or(ir);
    // An action that takes a `Caller` holds it against its `requires` on
    // entry. In a built program a caller comes only from where it is
    // verified: a route runner's server, or nowhere at all in a program
    // that starts at `main`, whose command line cannot carry one (refused
    // below, as `corvid run` refuses it). A library's catalog calls any
    // agent by name with arguments its host writes, so a host could name
    // any caller; a library keeps the refusal.
    for action in ir.actions.iter().filter(|_| matches!(entry, ObjectEntry::Library(_))) {
        if let Some(agent) = ir.agents.iter().find(|agent| agent.id == action.agent) {
            if agent.params.iter().any(|p| corvid_types::action_input::is_caller(&p.ty)) {
                return Err(CodegenError::not_supported(
                    format!("action `{}` takes a Caller; its authorization check requires the interpreter", action.name),
                    agent.span,
                ));
            }
        }
    }
    // A grounded number is a heap value, and only the uses listed in
    // `grounded_number` are lowered as one (grounded methods GM-4a).
    if let Some(crate::GroundedUse { found, span, .. }) = unsupported_grounded_number_use(ir) {
        return Err(CodegenError::not_supported(
            format!("{found}: native code does not carry a grounded number's sources there yet"),
            span,
        ));
    }
    // A grounded `Option` is a heap value holding the option, and only
    // the uses listed in `grounded_option` are lowered as one (GO-1).
    if let Some(crate::GroundedUse { found, span, .. }) = unsupported_grounded_option_use(ir) {
        return Err(CodegenError::not_supported(
            format!("{found}: native code does not carry a grounded `Option`'s sources there yet"),
            span,
        ));
    }
    // Run the ownership analysis pass before codegen.
    // Output is a transformed IrFile with borrow_sig populated on
    // every agent. Codegen downstream consults borrow_sig at call
    // sites to skip the callee-entry retain + scope-exit release
    // pair for Borrowed parameters.
    // `JsonError` becomes an ordinary record before ownership analysis,
    // so its values are reference counted like any record's.
    let NativeProgram { file: ir, connector_specs, python_calls, caller_params, tables } = native_program::rewritten_for_native(ir)?;
    let (ir_analyzed, _summaries) = ownership::analyze(ir);

    let mut module = module::make_host_object_module(module_name)?;
    let _func_ids =
        lowering::lower_file(&ir_analyzed, &mut module, entry, tools_via_registry, connector_specs.as_deref(), python_calls, job_runner_table.as_ref(), route_runner.as_ref().map(|(routes, facts)| (routes.as_slice(), *facts)), caller_params, tables, built_for)?;
    if let Some(bytes) = embedded_descriptor {
        define_embedded_descriptor(&mut module, bytes)?;
    }
    if let Some(bytes) = embedded_attestation {
        define_embedded_attestation(&mut module, bytes)?;
    }
    let product = module.finish();
    let bytes = product
        .emit()
        .map_err(|e| CodegenError::cranelift(format!("object emit: {e}"), span_zero()))?;
    if let Some(parent) = object_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CodegenError::io(format!("create {}: {e}", parent.display())))?;
    }
    std::fs::write(object_path, bytes)
        .map_err(|e| CodegenError::io(format!("write {}: {e}", object_path.display())))?;
    Ok(())
}

/// Compile + link `ir` into a native binary at `bin_path`. Picks the
/// entry agent automatically: the sole agent, or the one named `main`
/// if multiple are present.
///
/// `extra_tool_libs` holds additional `.lib` / `.a` paths the linker
/// should pull in. Native tool dispatch uses this for the tool-implementation
/// staticlib: `cargo build` produces `libuser_tools.a`, the path goes
/// here, and the linker resolves `__corvid_tool_<name>` symbols
/// emitted by `IrCallKind::Tool` codegen. An empty list means no
/// user-provided tools — tool-using programs will fail to link with
/// an unresolved-symbol error, which is the correct outcome. The
/// driver surfaces a friendlier error earlier.
pub fn build_native_to_disk(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
) -> Result<PathBuf, CodegenError> {
    build_native_to_disk_with(ir, module_name, bin_path, extra_tool_libs, BuiltFor::default())
}

/// [`build_native_to_disk`], for what `built_for` says.
pub fn build_native_to_disk_with(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
    built_for: BuiltFor,
) -> Result<PathBuf, CodegenError> {
    build_program_to_disk_with(ir, module_name, bin_path, extra_tool_libs, None, built_for)
}

/// [`build_native_to_disk_with`], for a program that checks `start` before
/// it runs its entry agent, as `corvid run` checks them.
pub fn build_program_to_disk_with(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
    start: Option<StartTables<'_>>,
    built_for: BuiltFor,
) -> Result<PathBuf, CodegenError> {
    let entry = pick_entry_agent(ir)?;
    lowering::check_entry_boundary(entry, &ir.types)?;
    let out_bin = link::binary_path_for(
        bin_path.parent().unwrap_or(Path::new(".")),
        bin_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("program"),
    );
    let obj_dir = tempfile::Builder::new()
        .prefix("corvid-obj-")
        .tempdir()
        .map_err(|e| CodegenError::io(format!("tempdir: {e}")))?;
    let object_path = obj_dir.path().join(format!("{module_name}.o"));
    // Native binary: tools are linked in via `extra_tool_libs`, so
    // dispatch calls the typed `__corvid_tool_<name>` wrapper directly.
    compile_object(ir, module_name, &object_path, ObjectEntry::Agent(&entry.name, start), None, None, false, built_for)?;
    link::link_binary(&object_path, &entry.name, &out_bin, extra_tool_libs)?;
    Ok(out_bin)
}

/// Compile + link `ir` into a job runner at `bin_path` (native durable
/// jobs ND-2): one binary, bound to a durable job by `CORVID_JOB_QUEUE`
/// and `CORVID_JOB_ID`, that runs whichever agent the job names with the
/// job's arguments and records the job's outcome for its worker.
/// `extra_tool_libs` as for [`build_native_to_disk`].
pub fn build_job_runner_to_disk(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
    checked_tables: &[corvid_runtime::tables::DeclaredTable],
    declared_schemas: &corvid_runtime::tables::DeclaredSchemas,
) -> Result<PathBuf, CodegenError> {
    build_job_runner_to_disk_with(ir, module_name, bin_path, extra_tool_libs, checked_tables, declared_schemas, BuiltFor::default())
}

/// [`build_job_runner_to_disk`], for what `built_for` says.
pub fn build_job_runner_to_disk_with(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
    checked_tables: &[corvid_runtime::tables::DeclaredTable],
    declared_schemas: &corvid_runtime::tables::DeclaredSchemas,
    built_for: BuiltFor,
) -> Result<PathBuf, CodegenError> {
    let out_bin = link::binary_path_for(
        bin_path.parent().unwrap_or(Path::new(".")),
        bin_path.file_stem().and_then(|s| s.to_str()).unwrap_or("jobs"),
    );
    let obj_dir = tempfile::Builder::new()
        .prefix("corvid-obj-")
        .tempdir()
        .map_err(|e| CodegenError::io(format!("tempdir: {e}")))?;
    let object_path = obj_dir.path().join(format!("{module_name}.o"));
    compile_object(ir, module_name, &object_path, ObjectEntry::JobRunner(checked_tables, declared_schemas), None, None, false, built_for)?;
    link::link_binary(&object_path, "main", &out_bin, extra_tool_libs)?;
    Ok(out_bin)
}

/// Compile + link `ir` into a built server's route runner at `bin_path`
/// (native route handlers NR-1): one binary, run once per request, that runs
/// the route its server matched. `extra_tool_libs` as for
/// [`build_native_to_disk`].
pub fn build_route_runner_to_disk(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
    facts: &route_runner::RunnerFacts,
) -> Result<PathBuf, CodegenError> {
    build_route_runner_to_disk_with(ir, module_name, bin_path, extra_tool_libs, facts, BuiltFor::default())
}

/// [`build_route_runner_to_disk`], for what `built_for` says.
pub fn build_route_runner_to_disk_with(
    ir: &IrFile,
    module_name: &str,
    bin_path: &Path,
    extra_tool_libs: &[&Path],
    facts: &route_runner::RunnerFacts,
    built_for: BuiltFor,
) -> Result<PathBuf, CodegenError> {
    let out_bin = link::binary_path_for(
        bin_path.parent().unwrap_or(Path::new(".")),
        bin_path.file_stem().and_then(|s| s.to_str()).unwrap_or("routes"),
    );
    let obj_dir = tempfile::Builder::new()
        .prefix("corvid-obj-")
        .tempdir()
        .map_err(|e| CodegenError::io(format!("tempdir: {e}")))?;
    let object_path = obj_dir.path().join(format!("{module_name}.o"));
    compile_object(ir, module_name, &object_path, ObjectEntry::RouteRunner(facts), None, None, false, built_for)?;
    link::link_binary(&object_path, "main", &out_bin, extra_tool_libs)?;
    Ok(out_bin)
}

pub fn build_library_to_disk(
    ir: &IrFile,
    module_name: &str,
    output_path: &Path,
    target: BuildTarget,
    extra_tool_libs: &[&Path],
    embedded_descriptor: Option<&[u8]>,
    embedded_attestation: Option<&[u8]>,
) -> Result<PathBuf, CodegenError> {
    build_library_to_disk_with(ir, module_name, output_path, target, extra_tool_libs, embedded_descriptor, embedded_attestation, BuiltFor::default())
}

/// [`build_library_to_disk`], for what `built_for` says.
#[allow(clippy::too_many_arguments)]
pub fn build_library_to_disk_with(
    ir: &IrFile,
    module_name: &str,
    output_path: &Path,
    target: BuildTarget,
    extra_tool_libs: &[&Path],
    embedded_descriptor: Option<&[u8]>,
    embedded_attestation: Option<&[u8]>,
    built_for: BuiltFor,
) -> Result<PathBuf, CodegenError> {
    build_checked_library_to_disk_with(ir, module_name, output_path, target, extra_tool_libs, embedded_descriptor, embedded_attestation, None, built_for)
}

/// [`build_library_to_disk_with`], for a library that checks `start` at
/// its first call, as a built program checks them before it starts.
#[allow(clippy::too_many_arguments)]
pub fn build_checked_library_to_disk_with(
    ir: &IrFile,
    module_name: &str,
    output_path: &Path,
    target: BuildTarget,
    extra_tool_libs: &[&Path],
    embedded_descriptor: Option<&[u8]>,
    embedded_attestation: Option<&[u8]>,
    start: Option<StartTables<'_>>,
    built_for: BuiltFor,
) -> Result<PathBuf, CodegenError> {
    cdylib::build_library_to_disk(ir, module_name, output_path, target, extra_tool_libs, embedded_descriptor, embedded_attestation, start, built_for)
}

fn define_embedded_attestation(
    module: &mut cranelift_object::ObjectModule,
    bytes: &[u8],
) -> Result<(), CodegenError> {
    let data_id = module
        .declare_data(
            corvid_abi::CORVID_ABI_ATTESTATION_SYMBOL,
            Linkage::Export,
            false,
            false,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare embedded attestation: {e}"), span_zero())
        })?;
    let mut desc = DataDescription::new();
    desc.set_align(8);
    desc.define(bytes.to_vec().into_boxed_slice());
    module.define_data(data_id, &desc).map_err(|e| {
        CodegenError::cranelift(format!("define embedded attestation: {e}"), span_zero())
    })
}

fn define_embedded_descriptor(
    module: &mut cranelift_object::ObjectModule,
    bytes: &[u8],
) -> Result<(), CodegenError> {
    let data_id = module
        .declare_data(
            corvid_abi::CORVID_ABI_DESCRIPTOR_SYMBOL,
            Linkage::Export,
            false,
            false,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare embedded descriptor: {e}"), span_zero())
        })?;
    let mut desc = DataDescription::new();
    desc.set_align(8);
    desc.define(bytes.to_vec().into_boxed_slice());
    module.define_data(data_id, &desc).map_err(|e| {
        CodegenError::cranelift(format!("define embedded descriptor: {e}"), span_zero())
    })
}

/// Why `ir`'s entry agent cannot run as a native command-line program
/// (a parameter or result the boundary cannot carry), or `None`. The
/// rule the emitted `main` enforces, so `corvid run` can run such a
/// program on the interpreter instead of failing its native build.
pub fn native_entry_refusal(ir: &IrFile) -> Option<String> {
    let entry = pick_entry_agent(ir).ok()?;
    lowering::check_entry_boundary(entry, &ir.types).err().map(|err| match err.kind {
        errors::CodegenErrorKind::NotSupported(reason) => reason,
        other => other.to_string(),
    })
}

fn pick_entry_agent(ir: &IrFile) -> Result<&corvid_ir::IrAgent, CodegenError> {
    ir.entry_agent().ok_or_else(|| {
        CodegenError::no_entry_agent(
            ir.no_entry_agent_sentence(None, corvid_ir::StartedBy::Build).unwrap_or_default(),
        )
    })
}

/// The agent a built program starts with: [`IrFile::entry_agent`], the
/// rule `corvid run` follows too.
pub fn entry_agent(ir: &IrFile) -> Option<&corvid_ir::IrAgent> {
    ir.entry_agent()
}

/// Build-time fingerprint of the sources this native backend is built
/// from (its own, the runtime's and every workspace crate they depend
/// on) and its target triple; see `corvid-source-stamp`.
pub const NATIVE_BACKEND_ID: &str = include_str!(concat!(env!("OUT_DIR"), "/native-backend-id.txt"));

fn span_zero() -> corvid_ast::Span {
    corvid_ast::Span::new(0, 0)
}

/// Whether a builtin method call is grounded by its receiver or an argument
/// (grounded methods GM-1): the checker typed its result `Grounded` and one
/// of its operands is. Native code runs such a call on the plain values and
/// attaches the operands' sources to the result (GM-2).
pub fn grounded_method_call(result: &corvid_types::Type, receiver: &corvid_ir::IrExpr, args: &[corvid_ir::IrExpr]) -> bool {
    use corvid_types::Type;
    matches!(result, Type::Grounded(_))
        && std::iter::once(receiver).chain(args).any(|operand| matches!(operand.ty, Type::Grounded(_)))
}

/// Concatenating a grounded string needs ownership and provenance for the new value.
pub fn requires_grounded_string_concat(
    op: corvid_ast::BinaryOp,
    left: &corvid_types::Type,
    right: &corvid_types::Type,
) -> bool {
    use corvid_types::Type;
    op == corvid_ast::BinaryOp::Add
        && [left, right].iter().any(|ty| matches!(ty, Type::Grounded(inner) if **inner == Type::String))
}

/// Whether native code runs `ok_or` on this receiver, answering `answer`:
/// a plain `Option` native code holds, and a `Result` whose payload and
/// error are values native code holds. It is `unwrap_or`'s choice with the
/// answer wrapped, so it is lowered there.
pub fn native_ok_or(receiver: &corvid_types::Type, answer: &corvid_types::Type, question: NativeTypeQuestion) -> bool {
    use corvid_types::Type;
    is_native_option_type_for(receiver, question)
        && matches!(answer, Type::Result(ok, err) if is_native_value_type_for(ok, question) && is_native_value_type_for(err, question))
}

/// Whether native code runs `is_some` or `is_none` on this receiver: a
/// plain `Option` native code holds. Null is `None` in every native
/// layout of an `Option`, so each is a test of the pointer.
pub fn native_option_question(kind: corvid_types::BuiltinMethodKind, receiver: &corvid_types::Type, question: NativeTypeQuestion) -> bool {
    use corvid_types::{BuiltinMethodKind, Type};
    matches!(kind, BuiltinMethodKind::OptionIsSome | BuiltinMethodKind::OptionIsNone)
        && matches!(receiver, Type::Option(_))
        && is_native_option_type_for(receiver, question)
}

/// The item type of a stream native code runs: a prompt's answer as it
/// arrives, as text (`Stream<String>`, native streamed prompts NS-2) or
/// as typed items (`Stream<Review>`, NS-4). A stream of partial
/// snapshots, of streams, or of grounded or untrusted items runs on the
/// interpreter. Whether the item type itself has a native form is asked
/// where the stream is made (`native_public_json_type`).
pub fn native_stream_item(ty: &corvid_types::Type) -> Option<&corvid_types::Type> {
    use corvid_types::Type;
    match ty {
        Type::Stream(item) if !matches!(**item, Type::Partial(_) | Type::Stream(_) | Type::Grounded(_) | Type::Tainted(_) | Type::Uncertain(_) | Type::Unknown) => Some(item),
        _ => None,
    }
}

/// Whether `ty` is a stream native code runs ([`native_stream_item`]).
pub fn native_stream_type(ty: &corvid_types::Type) -> bool {
    native_stream_item(ty).is_some()
}

/// Whether native code runs `unwrap_or` on this receiver: a plain `Option`
/// or `Result` native code holds. One that carries sources or is untrusted
/// (`Grounded<Option<T>>`, `Tainted<...>`) is not such a receiver and is
/// refused by name.
pub fn native_unwrap_or(kind: corvid_types::BuiltinMethodKind, receiver: &corvid_types::Type, question: NativeTypeQuestion) -> bool {
    use corvid_types::{BuiltinMethodKind, Type};
    match (kind, receiver) {
        (BuiltinMethodKind::OptionUnwrapOr, Type::Option(_)) => is_native_option_type_for(receiver, question),
        (BuiltinMethodKind::ResultUnwrapOr, Type::Result(ok, err)) => {
            is_native_value_type_for(ok, question) && is_native_value_type_for(err, question)
        }
        _ => false,
    }
}

/// Whether native code runs a function value of this type: each parameter
/// is a value a named function can take, and the result one it can return
/// (or nothing). This is the question a named function's own signature is
/// asked, so a function value has no second list of types
/// (docs/proposals/function-values-in-native-code.md). A function that
/// returns a stream is refused here, because a stream is not such a value.
pub fn native_function_type(ty: &corvid_types::Type, question: NativeTypeQuestion) -> bool {
    use corvid_types::Type;
    matches!(ty, Type::Function { params, ret, .. }
        if params.iter().all(|p| is_native_value_type_for(p, question))
            && (matches!(**ret, Type::Nothing) || is_native_value_type_for(ret, question)))
}

/// Each local a lambda's body reads, with its type, when native code can
/// lower the body in the lambda's own function; `None` when it cannot.
///
/// The one body lowered there is what lifting leaves of every lambda
/// (`outage_lift`): a single call of an agent with names for arguments,
/// or that call checked. The body's work is in the agent, lowered as any
/// function's is, so there is no separate list of what a lambda may hold.
/// A lambda a list method writes into its loop is not lowered here at
/// all: its body becomes the loop's own (`list_transform_loop`).
pub fn native_lambda_locals(body: &corvid_ir::IrExpr) -> Option<Vec<(corvid_resolve::LocalId, corvid_types::Type)>> {
    use corvid_ir::IrExprKind;
    use corvid_resolve::LocalId;
    use corvid_types::Type;

    let call = match &body.kind {
        IrExprKind::Outage(corvid_ir::IrOutage::Checked(inner)) => inner,
        _ => body,
    };
    outage_lift::lifted_call(call)?;
    let IrExprKind::Call { args, .. } = &call.kind else { return None };
    let mut locals: Vec<(LocalId, Type)> = Vec::new();
    for arg in args {
        let IrExprKind::Local { local_id, .. } = &arg.kind else { return None };
        if !locals.iter().any(|(id, _)| id == local_id) {
            locals.push((*local_id, arg.ty.clone()));
        }
    }
    Some(locals)
}

pub fn native_string_method(kind: corvid_types::BuiltinMethodKind) -> bool {
    use corvid_types::BuiltinMethodKind::*;
    matches!(kind, StringLength | StringSubstring | StringToUpper | StringToLower | StringTrim
        | StringContains | StringStartsWith | StringEndsWith | StringSplit | StringReplace)
}

/// `list.join(separator)` on a list of strings: one runtime call, writing
/// the interpreter's text.
pub fn native_string_list_join(kind: corvid_types::BuiltinMethodKind, receiver: &corvid_types::Type) -> bool {
    use corvid_types::Type;
    kind == corvid_types::BuiltinMethodKind::ListJoin && matches!(receiver, Type::List(item) if **item == Type::String)
}

/// `int.to_string()`, `float.to_string()` and `bool.to_string()`: one
/// runtime call each, writing the interpreter's text
/// (`corvid_runtime::number_text`).
pub fn native_scalar_to_string(kind: corvid_types::BuiltinMethodKind) -> bool {
    use corvid_types::BuiltinMethodKind::*;
    matches!(kind, IntToString | FloatToString | BoolToString)
}

/// A number method native code runs: `abs`, `min`, `max` and `pow` on an
/// `Int` or a `Float`, and `sqrt`. The lowering and the build check both
/// ask this; [`number_method_can_stop`] names the ones that can fail.
pub fn native_number_method(kind: corvid_types::BuiltinMethodKind) -> bool {
    use corvid_types::BuiltinMethodKind::*;
    matches!(kind, IntAbs | IntMin | IntMax | IntPow | FloatAbs | FloatMin | FloatMax | FloatPow | FloatSqrt)
}

/// A number method that can stop the program: `abs` and `pow` on an `Int`
/// overflowing or given a negative exponent, `sqrt` of a negative number,
/// and `pow` on a `Float` with no finite answer. The build plan tests
/// after each in a library.
pub fn number_method_can_stop(kind: corvid_types::BuiltinMethodKind) -> bool {
    use corvid_types::BuiltinMethodKind::*;
    matches!(kind, IntAbs | IntPow | FloatSqrt | FloatPow)
}

pub fn native_numeric_conversion(kind: corvid_types::BuiltinMethodKind) -> bool {
    use corvid_types::BuiltinMethodKind::*;
    matches!(kind, IntToFloat | FloatToIntTruncated | FloatFloor | FloatCeil | FloatRound)
}

