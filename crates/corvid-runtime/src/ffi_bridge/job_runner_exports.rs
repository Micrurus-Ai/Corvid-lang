//! The calls a compiled job runner's `main` makes. The runner is bound to its job (`CORVID_JOB_QUEUE`,
//! `CORVID_JOB_ID`), so it reads the job's task and arguments from the
//! queue row itself. It picks the agent, decodes each argument by the
//! agent's parameter type through the public JSON mapping, runs it, and
//! records the outcome for its worker. Every refusal and the result's
//! fingerprint come from [`crate::job_arguments`], the interpreter
//! executor's own, so a job is refused and fingerprinted alike on both
//! tiers.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::abi::CorvidString;
use crate::job_arguments;
use crate::worker_pool::JobOutcome;

/// What the compiler knows about the program's agents: those a job may
/// run, by position; the actions' bodies, which a job never runs; the
/// agents whose parameters or result native code cannot carry, with why;
/// and every table the program declares, which the runner checks before it
/// reads its job.
///
/// Each agent carries its own name, which a refusal shows, and its job
/// name (`corvid_ir::IrFile::job_name`), which a job's task is matched
/// against through `corvid_ir::job_target`, the rule the interpreter's
/// executor uses, so an agent of an imported module is never taken for
/// one of the same name in another file.
#[derive(Deserialize)]
struct RunnerTable {
    agents: Vec<RunnableAgent>,
    actions: Vec<ActionBody>,
    unsupported: Vec<UnsupportedAgent>,
    checked_tables: Vec<crate::tables::DeclaredTable>,
    #[serde(default)]
    declared_schemas: crate::tables::DeclaredSchemas,
}

#[derive(Deserialize)]
struct RunnableAgent {
    name: String,
    job: String,
    params: Vec<String>,
}

#[derive(Deserialize)]
struct ActionBody {
    name: String,
    job: String,
}

#[derive(Deserialize)]
struct UnsupportedAgent {
    name: String,
    job: String,
    reason: String,
}

/// The agent this run runs, and its arguments as the job carries them.
struct Selected {
    agent: String,
    params: Vec<String>,
    arguments: Vec<Value>,
}

static SELECTED: OnceLock<Selected> = OnceLock::new();

/// Record `outcome` and end the run: status 0 for a job this program does
/// not run (`Skip`), 1 for a refusal.
fn finish(outcome: JobOutcome) -> ! {
    super::durable_job::record(&outcome);
    match outcome {
        JobOutcome::Failure { failure_kind, failure_fingerprint, .. } => {
            say!("corvid: the job is refused ({failure_kind}): {failure_fingerprint}");
            super::process_end::end_process(1)
        }
        _ => super::process_end::end_process(0),
    }
}

fn stop(message: String) -> ! {
    say!("corvid: {message}");
    super::process_end::end_process(1)
}

/// End the run with 1 and `message` as written: a refusal already in the
/// runtime's words.
fn stop_with(message: String) -> ! {
    say!("{message}");
    super::process_end::end_process(1)
}

/// The runner's own name, as its refusal names it.
fn runner_name() -> String {
    super::start_tables::started_as().unwrap_or_else(|| "this job runner".to_string())
}

/// The position in the table's `agents` of the agent the bound job names,
/// after every refusal the interpreter's executor makes.
///
/// First the program's tables are checked, as `corvid jobs run` checks
/// them before it takes work: a runner started directly, by a worker of
/// one's own, refuses with the same words and its own name while a table
/// is missing or behind its declaration, and leaves its job untouched in
/// the queue. Then a task this
/// program does not declare is skipped; an action's body, a payload of
/// the wrong shape or arity, and an agent native code cannot run are the
/// job's failure.
///
/// # Safety
/// `table` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_job_select(table: CorvidString) -> i64 {
    // SAFETY: the caller promises `table` is a live Corvid string.
    let table: RunnerTable = match serde_json::from_str(unsafe { table.as_str() }) {
        Ok(table) => table,
        Err(error) => stop(format!("internal compiler error: the job runner's agent table does not read: {error}")),
    };
    if let Some(refusal) = super::start_tables::refusal(&table.checked_tables, &table.declared_schemas, &runner_name()) {
        stop_with(refusal);
    }
    let runtime = super::state::bridge().corvid_runtime();
    let Some(bound) = runtime.durable_job() else {
        stop("a job runner runs one durable job: set CORVID_JOB_QUEUE to the queue's database and CORVID_JOB_ID to the job".to_string())
    };
    let job = match bound.queue.get(&bound.job_id) {
        Ok(Some(job)) => job,
        Ok(None) => stop(format!("the durable job `{}` is not in its queue", bound.job_id)),
        Err(error) => stop(format!("the durable job `{}` cannot be read: {error}", bound.job_id)),
    };
    // Every agent of the program, actions' bodies first, then those native
    // code cannot run, then those it runs: the task names one of them.
    let job_names: Vec<&str> = table
        .actions
        .iter()
        .map(|action| action.job.as_str())
        .chain(table.unsupported.iter().map(|agent| agent.job.as_str()))
        .chain(table.agents.iter().map(|agent| agent.job.as_str()))
        .collect();
    let position = match corvid_ir::job_target(&job.task, &job_names) {
        corvid_ir::JobTarget::Found(position) => position,
        other => finish(job_arguments::no_one_agent(&job.task, other)),
    };
    if let Some(action) = table.actions.get(position) {
        finish(job_arguments::action_body_refused(&action.name));
    }
    let position = position - table.actions.len();
    if let Some(unsupported) = table.unsupported.get(position) {
        finish(JobOutcome::Failure {
            failure_kind: "NativeUnsupported".to_string(),
            failure_fingerprint: format!("agent `{}` cannot run as compiled code: {}", unsupported.name, unsupported.reason),
            base_delay_ms: 1_000,
        });
    }
    let index = position - table.unsupported.len();
    let agent = &table.agents[index];
    let arguments = match job_arguments::job_arguments(&job.payload) {
        Ok(arguments) => arguments.to_vec(),
        Err(refused) => finish(refused),
    };
    if arguments.len() != agent.params.len() {
        finish(job_arguments::arity_refused(&agent.name, agent.params.len(), arguments.len()));
    }
    let selected = Selected { agent: agent.name.clone(), params: agent.params.clone(), arguments };
    if SELECTED.set(selected).is_err() {
        stop("internal compiler error: a job runner selected its agent twice".to_string());
    }
    index as i64
}

fn selected() -> &'static Selected {
    SELECTED.get().unwrap_or_else(|| stop("internal compiler error: a job runner read an argument before selecting its agent".to_string()))
}

/// The selected agent's argument at `index`, decoded by the plan of its
/// parameter's type, strictly, as the interpreter's executor reads it. One
/// that is not a value of the type is the job's failure (`PayloadType`).
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` must describe the parameter's type,
/// as for `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_job_argument(index: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    let selected = selected();
    let index = index as usize;
    let (Some(argument), Some(param)) = (selected.arguments.get(index), selected.params.get(index)) else {
        stop(format!("internal compiler error: the job runner read argument {index} of `{}`", selected.agent))
    };
    // SAFETY: the caller promises the plan describes the parameter's type.
    match unsafe { super::typed_json::native_value_from_json_checked(argument, plan, plan_len, typeinfos) } {
        Ok(bits) => bits,
        Err(problem) => finish(job_arguments::argument_refused(&selected.agent, param, &problem)),
    }
}

/// [`corvid_job_argument`] for a parameter whose type holds one with no
/// JSON form (a `List<Ranked<Note>>`), which native code holds as a record
/// of its own and so would read. The argument is first read by `check`, a
/// plan of the parameter's type as the program writes it, by the one
/// decoder the interpreter's executor uses: `[]` passes, and an item is
/// refused at its own place (`at `[0]``) in its words. Only then is it
/// decoded by `plan`, as native code holds it.
///
/// # Safety
/// `check` and `check_len` describe the parameter's type as written, and
/// `plan`, `plan_len` and `typeinfos` as native code holds it, each as for
/// `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_job_argument_by_written_type(
    index: i64,
    check: *const u8,
    check_len: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> i64 {
    let selected = selected();
    let (Some(argument), Some(param)) = (selected.arguments.get(index as usize), selected.params.get(index as usize)) else {
        stop(format!("internal compiler error: the job runner read argument {index} of `{}`", selected.agent))
    };
    // SAFETY: `check` is a plan of the parameter's written type, as the
    // caller promises.
    if let Some(problem) = unsafe { super::text_reads_as_its_type::why_json_is_not_the_plans_type(check, check_len, argument) } {
        finish(job_arguments::argument_refused(&selected.agent, param, &problem))
    }
    // SAFETY: as the caller promises for `plan`, `plan_len` and `typeinfos`.
    unsafe { corvid_job_argument(index, plan, plan_len, typeinfos) }
}

/// The selected agent returned `value`: its public JSON is printed, and the
/// job's success is recorded with the result's fingerprint. Returns 0, a
/// word, as every runner call does.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`,
/// `plan_len` and `typeinfos` as for `corvid_json_decode_typed`, or `plan`
/// null for an agent with no result.
#[no_mangle]
pub unsafe extern "C" fn corvid_job_succeeded(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // An agent with no result passes no plan, and succeeds with `null`.
    let output = if plan.is_null() {
        Value::Null
    } else {
        // SAFETY: `plan` is non-null here, and the caller promises `value`
        // is a live value of the plan's root type.
        match unsafe { super::typed_json::native_value_to_json(value, plan, plan_len, typeinfos) } {
            Ok(output) => output,
            Err(reason) => stop(format!("the job's result has no public JSON form: {reason}")),
        }
    };
    println!("{output}");
    super::durable_job::record(&job_arguments::succeeded_with(&output));
    0
}

/// Refuse the selected agent's argument at `index`, whose type, named
/// `type_name`, has no JSON form (a `Caller`): no job can supply one. The
/// failure is the interpreter executor's, in the public JSON decoder's
/// words. Never returns.
///
/// # Safety
/// `type_name` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_job_argument_without_form(index: i64, type_name: CorvidString) -> i64 {
    let selected = selected();
    let index = index as usize;
    let (Some(argument), Some(param)) = (selected.arguments.get(index), selected.params.get(index)) else {
        stop(format!("internal compiler error: the job runner refused argument {index} of `{}`", selected.agent))
    };
    // SAFETY: the caller promises `type_name` is a live Corvid string.
    let problem = corvid_public_json::no_json_form("", unsafe { type_name.as_str() }, argument).message();
    finish(job_arguments::argument_refused(&selected.agent, param, &problem))
}
