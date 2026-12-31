//! IR → Cranelift IR lowering.
//!
//! Native lowering starts with the scalar command-line boundary:
//! `Int` parameters and returns, integer literals, integer arithmetic
//! with overflow traps, agent-to-agent calls, parameter loads, and
//! `return`. Unsupported features raise `CodegenError::NotSupported`
//! with a descriptive feature boundary.

use crate::errors::CodegenError;
use cranelift_codegen::binemit::CodeOffset;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I32, I64, I8};
use cranelift_codegen::ir::{
    self as clir, AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    UserStackMap, Value as ClValue,
};
use cranelift_codegen::Context;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{DataDescription, FuncId, Linkage, Module};
use cranelift_object::ObjectModule;
use corvid_ast::{Backoff, BinaryOp, Span, UnaryOp};
use corvid_ir::{IrAgent, IrBlock, IrCallKind, IrExpr, IrExprKind, IrExternAbi, IrFile, IrLiteral, IrStmt};
use corvid_resolve::{DefId, LocalId};
use corvid_types::Type;
use std::collections::{BTreeSet, HashMap};

const _: () = {
    // A readable reminder: the earliest native path compiled only Int. Type checks
    // elsewhere should already have enforced this for well-typed programs.
};

/// Declare the imported runtime helpers (retain, release, string
/// concat / eq / cmp) and bundle their FuncIds with the overflow
/// handler into a `RuntimeFuncs`.
mod equality;
pub use equality::{compares_structurally, supports_list_contains, supports_structural_comparison, uses_structural_equality};
mod runtime;
use runtime::*;
pub use runtime::{is_native_option_type_for, is_native_value_type_for, is_refcounted_type_for, NativeTypeQuestion};
mod expr;
pub use expr::native_form_call;
use expr::*;
mod stmt;
use stmt::*;
mod prompt;
mod prompt_functions;
use prompt::*;
mod agent;
use agent::*;
mod entry;
use entry::*;
mod library_declare;
pub(crate) use library_declare::LIBRARY_DECLARE_SYMBOL;
pub(crate) use entry::check_entry_boundary;
pub(crate) use agent::cl_type_for;
mod public_json;
mod runtime_call;
mod rule_rounds;
mod rule_entries;
mod build_mark;
pub(crate) use build_mark::{declare_build_mark, declare_settings_mark, BuildMark};
mod table_call;
mod parallel;
pub(crate) mod job_runner;
mod route_main;
mod streaming;
pub(crate) use public_json::{native_edge_answer_type, native_edge_input_type};
pub use public_json::{native_declared_call_types, native_json_encodable_type, native_to_json_type, native_prompt_argument_type, native_prompt_reply_type, native_public_json_type, native_runtime_call_types};
use public_json::{lower_json_decode, lower_json_decode_or_trap, lower_json_encode, lower_to_json};

pub(crate) fn lower_file(
    ir: &IrFile,
    module: &mut ObjectModule,
    entry: crate::ObjectEntry<'_>,
    tools_via_registry: bool,
    connector_specs: Option<&str>,
    // The program's Python calls, as `python_calls::python_calls_json`
    // embeds them, read from the program as checked.
    python_calls: Option<String>,
    // A job runner's table of the program's agents, read from the program
    // as checked, before any agent was left out or lifted.
    job_runner_table: Option<&job_runner::RunnerTable>,
    // A built server's routes, for its route runner.
    route_runner: Option<(&[crate::route_runner::RunnerRoute], &crate::route_runner::RunnerFacts)>,
    // Each agent's caller parameters, by position, from the program as
    // checked (`route_parameter_record::caller_parameters`).
    caller_params: HashMap<DefId, Vec<usize>>,
    // The tables the program reaches, read from the program as checked.
    tables: crate::native_tables::NativeTables,
    // What the build was made for: a build for tests marks what it makes.
    built_for: crate::BuiltFor,
) -> Result<HashMap<String, FuncId>, CodegenError> {
    // The tables a built program checks before it starts, as the JSON its
    // start reads (`corvid_entry_check_tables`); none when it has none.
    let start_tables = match entry {
        crate::ObjectEntry::Agent(_, Some(start)) | crate::ObjectEntry::Library(Some(start)) if !start.checked.is_empty() => Some(
            serde_json::json!({ "checked_tables": start.checked, "declared_schemas": start.declared }).to_string(),
        ),
        _ => None,
    };
    let entry_agent_name = match entry {
        crate::ObjectEntry::Agent(name, _) => Some(name),
        crate::ObjectEntry::Library(_) | crate::ObjectEntry::JobRunner(..) | crate::ObjectEntry::RouteRunner(_) => None,
    };

    // A `match` arm that can raise an outage becomes a call to an agent
    // of its own, so the outage unwinds by ordinary returns
    // (recoverable failures TE-3).
    // A `parallel:` arm becomes one call of an agent with the locals it
    // reads, so native code runs every arm through one entry signature
    // (native parallel arms NP-3c).
    // Each guard of a prompt's route becomes an agent the expansion calls
    // before the prompt (native prompt routes GR-1).
    let routes_lifted = crate::route_lift::lift_prompt_routes(ir);
    let ir = routes_lifted.as_ref().unwrap_or(ir);
    let parallel_lifted = crate::outage_lift::lift_parallel_arms(ir);
    let ir = parallel_lifted.as_ref().unwrap_or(ir);
    let lifted = if tools_via_registry {
        crate::outage_lift::lift_failing_arms_in_library(ir)
    } else {
        crate::outage_lift::lift_failing_arms(ir)
    };
    let ir = lifted.as_ref().unwrap_or(ir);
    let mut func_ids: HashMap<String, FuncId> = HashMap::new();
    let mut func_ids_by_def: HashMap<DefId, FuncId> = HashMap::new();

    let overflow_func_id = declare_overflow_handler(module)?;

    // Declare the refcount + string runtime helpers. All take and
    // return `i64` (pointers / integers); we use I64 across the board
    // so the calling convention is uniform.
    let mut runtime = declare_runtime_funcs(module, overflow_func_id)?;
    runtime.line_starts = ir.line_starts.clone();
    runtime.sources = ir.sources.clone();
    runtime.agent_modules = ir.agent_modules.clone();
    // An action that takes a `Caller` checks its `requires` on entry, as the
    // interpreter checks every call.
    runtime.caller_params = caller_params;
    runtime.action_policies = ir
        .actions
        .iter()
        .map(|action| (action.agent, serde_json::json!({ "action": action.name, "roles": action.policy.roles, "permissions": action.policy.permissions }).to_string()))
        .collect();
    // An action whose `@approval` declares a risk shows it on every approval
    // card while its agent runs, as the interpreter does.
    runtime.declared_risks = ir
        .actions
        .iter()
        .filter_map(|action| Some((action.agent, action.approval.as_ref()?.risk.clone())))
        .collect();
    // Library targets (cdylib/staticlib) dispatch tool calls through the
    // runtime registry; native binaries call the linked tool wrapper.
    runtime.tools_via_registry = tools_via_registry;
    // A build for tests marks what it makes. A runner's parent says which
    // switches are on, as `corvid run` does for its own binary, so either
    // keeps the line to itself.
    let runner = matches!(entry, crate::ObjectEntry::JobRunner(..) | crate::ObjectEntry::RouteRunner(_));
    runtime.build_mark.for_tests = built_for.tests.then_some(runner || built_for.started_by_one_that_says_the_line);
    runtime.build_mark.settings = built_for.settings;
    if built_for.answers_server_checks {
        runtime.build_mark.server_checks = Some(build_mark::declare_server_checks(module)?);
    }

    // Populate the IR type registry so lowering functions can resolve
    // field offsets and constructor arities without threading `&IrFile`.
    for ty in &ir.types {
        runtime.ir_types.insert(ty.id, ty.clone());
    }
    runtime.ir_models = ir.models.clone();

    // Same pattern for tool declarations so the Cranelift
    // `IrCallKind::Tool` lowering can look up param + return types and
    // declare the matching `__corvid_tool_<name>` wrapper import.
    for tool in &ir.tools {
        runtime.ir_tools.insert(tool.id, tool.clone());
        // A tool the runtime implements, and a connector operation, is a
        // runtime-owned call (N2); every other tool a host implements.
        if !crate::host_tools::is_host_tool(ir, tool) {
            runtime.runtime_call_ops.insert(tool.id);
        }
    }
    // A job runner reaches the program's own tools by name at run time,
    // from the library its worker names (worker tools WT-2): nothing is
    // linked for them. A build for tests links its tools as a plain build
    // does: a tool stand-in it honours answers first all the same, since
    // the runtime asks its own tools before the linked ones.
    runtime.tools_at_run_time = tools_via_registry || matches!(entry, crate::ObjectEntry::JobRunner(..));
    // A route runner links the program's tools as its native binary does.

    // Same pattern for prompt declarations. `IrCallKind::Prompt`
    // lowering reads each prompt's params + template + return type to
    // emit signature-aware bridge calls.
    for prompt in &ir.prompts {
        runtime.ir_prompts.insert(prompt.id, prompt.clone());
    }

    // Capture per-agent borrow_sig into the runtime
    // table so call-site lowering can consult it without threading
    // `&IrFile` through every function. Agents with `borrow_sig =
    // None` fall through to the pre-17b behavior (all params Owned).
    runtime.model_declarations = corvid_runtime::model_declarations::model_declarations_json(ir);
    runtime.python_calls = python_calls;
    runtime.python_checked_at_start = !matches!(entry, crate::ObjectEntry::RouteRunner(_));
    runtime.shown_program = ir.sources.as_ref().map(|sources| sources.root.shown.clone()).unwrap_or_default();
    // Every target reads its tables where they are registered before its
    // runtime starts: a built program, a built server's route runner and a
    // job runner in their `main`, a library in `corvid_library_declare`,
    // which only a library that dispatches its tools through the registry
    // has (below). Any other build refuses a table operation by name.
    runtime.tables_run_here = match entry {
        crate::ObjectEntry::Agent(..) | crate::ObjectEntry::RouteRunner(_) | crate::ObjectEntry::JobRunner(..) => !tools_via_registry,
        crate::ObjectEntry::Library(_) => tools_via_registry,
    };
    runtime.tables = tables;
    runtime.traces_declaration = corvid_runtime::trace_directory::traces_declaration_json(ir);
    runtime.local_models_declaration = corvid_runtime::ffi_bridge::model_exports::native_model_imports_json(ir);
    runtime.root_dir = ir.root_dir.clone();
    runtime.agent_reach = ir.agents.iter().map(|agent| (agent.id, corvid_ir::reach_of(agent))).collect();
    for agent in &ir.agents {
        if let Some(budget) = agent.cost_budget {
            runtime.agent_budgets.insert(agent.id, budget);
        }
        if let Some(sig) = &agent.borrow_sig {
            runtime.agent_borrow_sigs.insert(agent.id, sig.clone());
        }
        runtime.agent_function_values.insert(agent.id, runtime::FunctionValueName {
            names: agent.params.iter().map(|param| param.name.clone()).collect(),
            source: corvid_ir::declaration_identity(agent.id, &|id| runtime.agent_reach.get(&id).cloned()),
            captures: false,
        });
    }

    // Emit per-type metadata in dependency order:
    //
    //   1. Struct destructors (existing): release refcounted fields
    //      when rc→0. Only for structs with refcounted fields.
    //   2. Struct trace fns (new in 17a): walk refcounted fields for
    //      the collector's mark walk. Emitted for every refcounted struct —
    //      even ones with no refcounted fields get an empty-body
    //      trace so dispatch is uniform (linker folds duplicates).
    //   3. Struct typeinfo blocks (new): .rodata record referenced
    //      from the allocation header. Relocations point at the
    //      destructor + trace fns emitted above.
    //   4. Result destructors / traces / typeinfos: one per concrete
    //      Result<T, E> type mentioned in the IR.
    //   5. Wide Option<T> traces / typeinfos: one per concrete scalar
    //      Option<T> type mentioned in the IR.
    //   6. List typeinfo blocks (new): one per concrete List<T> type
    //      walked out of the IR. Element-types emit first so outer
    //      list typeinfos can reference them via elem_typeinfo.
    //
    // All must land before agent bodies are lowered so
    // IrCallKind::StructConstructor and IrExprKind::List have
    // typeinfos to reference at allocation sites.

    // Structs: destructors (only for refcounted fields), traces
    // (every struct, empty body if no refcounted fields — linker
    // folds duplicates), typeinfos (every struct, uniform allocation
    // path). The pre-17a "primitive-only structs skip typeinfo"
    // short-circuit is gone — uniformity means 17d doesn't need a
    // special case for them in the mark walk.
    for ty in &ir.types {
        let has_refcounted_field = ty.fields.iter().any(|f| is_refcounted_type(&f.ty));
        let destroy_id = if has_refcounted_field {
            let id = define_struct_destructor(module, ty, &runtime)?;
            runtime.struct_destructors.insert(ty.id, id);
            Some(id)
        } else {
            None
        };
        let trace_id = define_struct_trace(module, ty, &runtime)?;
        runtime.struct_traces.insert(ty.id, trace_id);
        let typeinfo_id = emit_struct_typeinfo(module, ty, destroy_id, trace_id, &runtime)?;
        runtime.struct_typeinfos.insert(ty.id, typeinfo_id);
        for (index, variant) in ty.variants.iter().enumerate() {
            let tag = corvid_ir::IrField { name: "tag".into(), ty: Type::Int, refinement: None, label: None, json_key: None, span: variant.span };
            let layout = corvid_ir::IrType {
                id: ty.id, name: format!("variant.{}.{}", ty.id.0, index),
                fields: std::iter::once(tag).chain(variant.fields.iter().cloned()).collect(),
                variants: Vec::new(), span: variant.span,
            };
            let destroy = if variant.fields.iter().any(|f| is_refcounted_type(&f.ty)) {
                Some(define_struct_destructor(module, &layout, &runtime)?)
            } else { None };
            let trace = define_struct_trace(module, &layout, &runtime)?;
            let info = emit_struct_typeinfo(module, &layout, destroy, trace, &runtime)?;
            runtime.variant_typeinfos.insert((ty.id, index as u32), info);
        }
    }

    // Results: fixed-size tagged wrappers. Each wrapper stores
    // `[tag: i64 | payload-slot: 8B]`. The concrete per-type
    // destructor/trace decides whether the active branch payload
    // needs refcount release/marking.
    for result_ty in collect_result_types(ir) {
        let (ok_ty, err_ty) = match &result_ty {
            Type::Result(ok, err) => ((**ok).clone(), (**err).clone()),
            _ => continue,
        };
        let has_refcounted_branch = is_refcounted_type(&ok_ty) || is_refcounted_type(&err_ty);
        let destroy_id = if has_refcounted_branch {
            let id = define_result_destructor(module, &result_ty, &ok_ty, &err_ty, &runtime)?;
            runtime.result_destructors.insert(result_ty.clone(), id);
            Some(id)
        } else {
            None
        };
        let trace_id = define_result_trace(module, &result_ty, &ok_ty, &err_ty, &runtime)?;
        runtime.result_traces.insert(result_ty.clone(), trace_id);
        let typeinfo_id = emit_result_typeinfo(module, &result_ty, destroy_id, trace_id, &runtime)?;
        runtime.result_typeinfos.insert(result_ty, typeinfo_id);
    }

    // Wrapper-backed options: `None` stays the zero pointer, while
    // `Some(...)` allocates a tiny typed wrapper storing the payload in
    // one slot. This is required both for wide scalar payloads and for
    // nested `Option<T>` shapes where bare nullable-pointer encoding
    // would collapse `Some(None)` into outer `None`.
    for option_ty in collect_option_types(ir) {
        let payload_ty = match &option_ty {
            Type::Option(inner) => (**inner).clone(),
            _ => continue,
        };
        let destroy_id = if is_refcounted_type(&payload_ty) {
            Some(define_option_destructor(module, &option_ty, &payload_ty, &runtime)?)
        } else {
            None
        };
        let trace_id = define_option_trace(module, &option_ty, &payload_ty, &runtime)?;
        let typeinfo_id = emit_option_typeinfo(module, &option_ty, destroy_id, trace_id, &runtime)?;
        runtime.option_typeinfos.insert(option_ty, typeinfo_id);
    }

    // Lists: collect every concrete element type the IR mentions, in
    // dependency order (inner before outer), then emit one typeinfo
    // per concrete list type. For refcounted element types the
    // elem_typeinfo slot gets a relocation to the element's typeinfo
    // (String built-in, struct, nested result, or nested list).
    let list_elem_types = collect_list_element_types(ir);
    for elem_ty in list_elem_types {
        let elem_typeinfo_data_id = typeinfo_data_for_refcounted_payload(&elem_ty, &runtime);
        let list_ti_id =
            emit_list_typeinfo(module, &elem_ty, elem_typeinfo_data_id, &runtime)?;
        runtime.list_typeinfos.insert(elem_ty, list_ti_id);
    }

    // Pass 1: declare every agent. Signatures are Int + Bool only for
    // the early native tier. Symbols are mangled so user agent names (e.g. `main`,
    // `printf`, `malloc`) cannot collide with C runtime symbols at link
    // time. Only the trampoline is exported (`corvid_entry`).
    // A route that answers a page returns its page and the refusal it was
    // returned with, side by side (`return status 422 <page>`).
    runtime.page_handlers = ir
        .servers
        .iter()
        .flat_map(|server| &server.routes)
        .filter(|route| route.response_kind == corvid_ast::RouteResponseKind::Html)
        .filter_map(|route| ir.agents.iter().find(|agent| agent.name == route.handler_agent))
        .map(|agent| agent.id)
        .collect();
    for agent in &ir.agents {
        reject_unsupported_types(agent)?;
        let mut sig = module.make_signature();
        for p in &agent.params {
            sig.params.push(AbiParam::new(cl_type_for(&p.ty, p.span)?));
        }
        if !matches!(agent.return_ty, Type::Nothing) {
            sig.returns
                .push(AbiParam::new(cl_type_for(&agent.return_ty, agent.span)?));
        }
        if runtime.page_handlers.contains(&agent.id) {
            sig.returns.push(AbiParam::new(I64));
        }
        let mangled = mangle_agent_symbol(&agent.name, agent.id);
        let id = module
            .declare_function(&mangled, Linkage::Local, &sig)
            .map_err(|e| {
                CodegenError::cranelift(
                    format!("declare agent `{}` (as `{mangled}`): {e}", agent.name),
                    agent.span,
                )
            })?;
        func_ids.insert(agent.name.clone(), id);
        func_ids_by_def.insert(agent.id, id);
    }

    // Each agent's IR gets the ownership pass (`insert_dup_drop`)
    // before codegen sees it: the pass places every Dup and Drop, and
    // the expression lowerings retain and release only where it leaves
    // that to them.

    // Which calls can raise an outage, for the expansion below and the
    // call lowerings (recoverable failures TE-3).
    // A library's host reads a failure as the call's status, so an
    // `approve` can fail there (library failures LF-1).
    runtime.outage_plan = if tools_via_registry {
        crate::outage_plan::OutagePlan::for_library(ir)
    } else {
        crate::outage_plan::OutagePlan::for_file(ir)
    };
    // Each `parallel:` block's arms, worst cases and reversibility.
    runtime.parallel_plans = parallel::group_plans(ir);

    // A call to a streaming agent opens its stream through the agent's
    // entry (NS-6b), so each entry is declared before any body is lowered.
    streaming::declare_streaming_entries(module, ir, &mut runtime)?;

    // The functions a calc rule reaches count its rounds (`rule_rounds`).
    runtime.rules.reached = crate::rule_rounds::reached_by_rules(ir);
    runtime.rules.functions = runtime.rules.reached.iter().filter_map(|id| Some((*id, *func_ids_by_def.get(id)?))).collect();

    // Pass 2: define each agent's body.
    for agent in &ir.agents {
        let &func_id = func_ids_by_def
            .get(&agent.id)
            .expect("declared in pass 1");
        // A local some path reads before anything writes it would read as
        // zero in Cranelift, in silence; refuse to build instead.
        if let Some(read) = crate::dataflow::unwritten_read(agent) {
            return Err(CodegenError::internal(
                format!(
                    "`{}` in `{}` is read on a path where nothing gave it a value; the checker should have refused this, so it is a fault in Corvid, not in your program",
                    read.name, agent.name
                ),
                read.span,
            ));
        }
        let transformed = crate::pair_elim::eliminate_pairs(crate::dup_drop::insert_dup_drop_with(agent, &runtime.outage_plan));
        let effect_info = crate::scope_reduce::analyze_effects(&transformed);
        let transformed = crate::scope_reduce::reduce_scope(transformed, &effect_info);
        runtime.prompt_pins = crate::latency_rc::analyze_prompt_pins(&transformed)
            .pinned_by_span()
            .clone();
        define_agent(module, &transformed, func_id, &func_ids_by_def, &runtime)?;
    }

    streaming::define_streaming_entries(module, ir, &func_ids_by_def, &runtime)?;
    // The program's rules, for the runtime's decoder to run on what it
    // decodes (`rule_entries`).
    rule_entries::define_rule_entries(module, ir, &mut runtime)?;

    // A library installs its declarations through one exported function,
    // which its runtime calls before it starts and each wrapper calls too
    // (library failures LF-2b).
    if tools_via_registry && matches!(entry, crate::ObjectEntry::Library(_)) {
        let declare = library_declare::declare_library_declarations(module)?;
        library_declare::define_library_declarations(module, &runtime, declare, start_tables.as_deref())?;
        runtime.library_declare = Some(declare);
    }
    for agent in &ir.agents {
        if matches!(agent.extern_abi, Some(IrExternAbi::C)) {
            let &func_id = func_ids_by_def.get(&agent.id).expect("declared in pass 1");
            define_extern_c_wrapper(module, agent, func_id, &runtime)?;
        }
    }

    // Pass 3: emit the `corvid_entry` trampoline if an entry agent was
    // requested. It calls the chosen agent (must be parameter-less and
    // Int-returning, checked by the driver) and returns its value.
    if let Some(entry_name) = entry_agent_name {
        let entry_agent = ir
            .agents
            .iter()
            .find(|a| a.name == entry_name)
            .ok_or_else(|| {
                CodegenError::cranelift(
                    format!("entry agent `{entry_name}` not present in IR"),
                    Span::new(0, 0),
                )
            })?;
        let entry_func_id = *func_ids_by_def
            .get(&entry_agent.id)
            .expect("declared in pass 1");
        // Codegen-emitted main calls `corvid_runtime_init()`
        // and registers `corvid_runtime_shutdown` via atexit ONLY if the
        // program actually uses the async runtime. Pure-computation
        // programs skip these calls to preserve startup
        // benchmark numbers — multi-thread tokio startup is ~5-10ms on
        // Windows, which would otherwise regress every tool-free
        // `corvid run` invocation.
        let uses_runtime = ir_uses_runtime(ir);
        // The connector specs `compile_to_object` projected from the
        // program as checked; installed before the runtime is built.
        emit_entry_main(
            module,
            entry_agent,
            entry_func_id,
            &runtime,
            // Checking the tables reads the database, through the runtime,
            // and so is the Python a program imports checked before it
            // starts, whether or not the program calls it.
            uses_runtime || connector_specs.is_some() || start_tables.is_some() || runtime.python_calls.is_some(),
            connector_specs,
            start_tables.as_deref(),
        )?;
    }

    if let Some((routes, facts)) = route_runner {
        route_main::emit_route_runner_main(module, ir, routes, facts, &func_ids_by_def, &runtime, connector_specs)?;
    }
    if let Some(table) = job_runner_table {
        job_runner::emit_job_runner_main(module, ir, table, &func_ids_by_def, &runtime, connector_specs)?;
    }

    // Emit the `corvid_stack_maps` table after every
    // function has been compiled (so `runtime.stack_maps` is fully
    // populated). Emit even when empty so downstream consumers
    // (`corvid_stack_maps_find` in the runtime) never hit unresolved-
    // symbol errors on programs with no refcounted values.
    // Every function value is compiled, so the table a prompt reads their
    // parameter names from is complete.
    prompt_functions::define_names_table(module, &runtime)?;
    emit_stack_map_table(module, &runtime)?;

    Ok(func_ids)
}

/// Does this IR contain any construct that needs the async runtime
/// bridge at execution time? Tool calls, prompt calls, and approve
/// statements all route through the tokio runtime.
// Silence warnings for fields we expect to use soon.
#[allow(dead_code)]
fn _force_use(_: MemFlags, _: Signature) {}

/// Declare the handler a failed arithmetic operation stops the program
/// through: `corvid_runtime_fail(kind, line)`, which does not return.
pub(crate) fn declare_overflow_handler<M: Module>(module: &mut M) -> Result<FuncId, CodegenError> {
    let mut overflow_sig = module.make_signature();
    overflow_sig.params.clear();
    overflow_sig.params.push(AbiParam::new(I64));
    overflow_sig.params.push(AbiParam::new(I64));
    overflow_sig.returns.clear();
    module
        .declare_function(OVERFLOW_HANDLER_SYMBOL, Linkage::Import, &overflow_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare overflow handler: {e}"), Span::new(0, 0))
        })
}
