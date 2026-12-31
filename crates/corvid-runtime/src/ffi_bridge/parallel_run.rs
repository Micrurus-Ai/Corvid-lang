//! Running a group of compiled arms, a `parallel:` block or a fan-out, the
//! way the interpreter runs one.
//!
//! The rules are `crate::parallel_group`'s and the scheduling is
//! `arm_scheduler`'s; this ties them to native code's tracer and budget:
//!
//! - each arm writes its own trace buffer, through a runtime of its own that
//!   the bridge hands out while the arm runs, between its
//!   `parallel.branch.started` and `parallel.branch.finished` records;
//! - at the join the buffers are flushed in arm order, so a trace reads the
//!   same whatever order the arms finished in;
//! - each arm's spend is charged to the code that started the group, in arm
//!   order;
//! - on replay the arms run one after another, in arm order, and each arm's
//!   gate stops a recorded-cancelled arm at its recorded call.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::arm_scheduler::{current_gate, run_arms, ArmBody, ArmEnded};
use crate::observation_handles::charge_spend;
use crate::parallel_group::{ArmGroup, ArmOutcome, ArmPlan, GroupForm};
use crate::Runtime;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

/// How a group ran: each arm's end in arm order (`None` for an arm a failure
/// kept from starting), each arm's outcome, and whether the group as a whole
/// was cancelled, which happens only when the arm it runs inside was.
pub struct GroupRun<R> {
    pub arms: Vec<Option<ArmEnded<R>>>,
    pub outcomes: Vec<ArmOutcome>,
    pub cancelled: bool,
}

/// Runs `bodies` as the arms of one group on `runtime`, at most `limit` at a
/// time (`None`: all at once). `plans` gives each arm's name and worst case;
/// `outcome_of` says how an arm that ended did.
pub fn run_group<R: 'static>(
    handle: &tokio::runtime::Handle,
    runtime: &Arc<Runtime>,
    form: GroupForm<'_>,
    limit: Option<usize>,
    plans: &[ArmPlan],
    bodies: Vec<Box<dyn FnOnce() -> R>>,
    outcome_of: impl Fn(&ArmEnded<R>) -> ArmOutcome,
) -> GroupRun<R> {
    let group = Rc::new(ArmGroup::schedule(runtime, form, limit, plans, current_gate()));
    let replay = runtime.is_replay_mode();
    let mut buffers = Vec::with_capacity(bodies.len());
    let mut arm_runtimes = Vec::with_capacity(bodies.len());
    let mut arms = Vec::with_capacity(bodies.len());
    for (index, run) in bodies.into_iter().enumerate() {
        let (tracer, buffer) = runtime.tracer().buffered();
        let arm_runtime = Arc::new(runtime.with_arm_tracer(tracer));
        buffers.push(buffer);
        arm_runtimes.push(arm_runtime.clone());
        let starting = group.clone();
        let started_on = arm_runtime.clone();
        arms.push(
            ArmBody::new(move || {
                starting.branch_started(&started_on, index);
                run()
            })
            .with_runtime(arm_runtime)
            .with_gate(group.gate(index)),
        );
    }
    // Replay runs the arms in arm order, one at a time, as they were flushed.
    let at_once = if replay { 1 } else { limit.unwrap_or(arms.len()) };
    let ended = run_arms(handle, arms, at_once, |index, ended| {
        let outcome = outcome_of(ended);
        group.branch_finished(&arm_runtimes[index], index, outcome, ended.spend.cost_usd());
        if replay {
            // Every arm replays to its recorded terminal.
            return true;
        }
        group.settle(outcome);
        !group.cancelled()
    });

    for buffer in &buffers {
        runtime.tracer().flush_buffer(buffer);
    }
    let mut outcomes = Vec::with_capacity(ended.len());
    let mut costs = Vec::with_capacity(ended.len());
    for arm in &ended {
        match arm {
            Some(ended) => {
                charge_spend(ended.spend);
                outcomes.push(outcome_of(ended));
                costs.push((outcome_of(ended), ended.spend.cost_usd()));
            }
            // An arm a failure kept from starting is cancelled and cost
            // nothing.
            None => {
                outcomes.push(ArmOutcome::Cancelled);
                costs.push((ArmOutcome::Cancelled, 0.0));
            }
        }
    }
    group.finish(runtime, &costs);
    let cancelled = ArmGroup::was_cancelled(&outcomes);
    GroupRun { arms: ended, outcomes, cancelled }
}

/// One arm as native code generates it: it reads the locals its call needs
/// from `env` and writes its result's 64 bits to `out`, so every arm has
/// the same signature whatever its type.
pub type CompiledArm = unsafe extern "C" fn(env: *const i64, out: *mut i64);

/// A group as the compiler describes it, from its source form and each
/// arm's worst case (`corvid_ir::parallel_profile`).
#[derive(Debug, serde::Deserialize)]
pub(crate) struct CompiledGroupPlan {
    /// `block` or `fan_out`.
    form: String,
    /// The fan-out's item name.
    #[serde(default)]
    var: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    arms: Vec<CompiledArmPlan>,
}

#[derive(Debug, serde::Deserialize)]
struct CompiledArmPlan {
    name: String,
    cost: f64,
    reversible: bool,
    /// The worst case as exact decimal text, which a fan-out's check
    /// before it starts multiplies by its item count.
    #[serde(default)]
    cost_exact: Option<String>,
}

impl CompiledGroupPlan {
    pub(crate) fn from_text(text: &str) -> Result<Self, String> {
        let plan: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        match plan.form.as_str() {
            "block" => Ok(plan),
            "fan_out" if plan.var.is_some() => Ok(plan),
            other => Err(format!("unknown group form `{other}`")),
        }
    }

    fn form(&self) -> GroupForm<'_> {
        match self.var.as_deref() {
            Some(var) if self.form == "fan_out" => GroupForm::FanOut { var },
            _ => GroupForm::Block,
        }
    }

    fn arm_plans(&self) -> Vec<ArmPlan> {
        self.arms
            .iter()
            .map(|arm| ArmPlan { name: arm.name.clone(), cost: arm.cost, reversible: arm.reversible })
            .collect()
    }
}

/// How native code decides an arm's outcome: a held cancellation, then a
/// held outage; an arm that returned without either completed. A failure
/// that is not an outage stops the program inside the arm, as it does at
/// any native call.
fn compiled_outcome(ended: &ArmEnded<i64>) -> ArmOutcome {
    if ended.cancelled {
        ArmOutcome::Cancelled
    } else if ended.failure.is_some() {
        ArmOutcome::Errored
    } else {
        ArmOutcome::Completed
    }
}

/// Runs a compiled group on `runtime` and writes each completed arm's bits
/// to `results` (zero for the others). The group's failure, the first in
/// arm order, is raised in the calling code's own slot, whole, so it
/// unwinds to a `try` or stops the program as the failing call would have.
/// A group cancelled because the arm it runs inside was holds a
/// cancellation, so that arm unwinds too.
///
/// # Safety
/// Each `(arm, env)` must be a compiled arm and the environment it reads;
/// `results` must have room for one `i64` per arm.
pub(crate) unsafe fn run_compiled_group(
    handle: &tokio::runtime::Handle,
    runtime: &Arc<Runtime>,
    plan: &CompiledGroupPlan,
    arms: &[(CompiledArm, *const i64)],
    results: *mut i64,
) {
    // SAFETY: `arms` and `results` meet this function's `# Safety`, which is the whole of
    // `run_compiled_arms`'s contract.
    unsafe { run_compiled_arms(handle, runtime, plan.form(), plan.limit, &plan.arm_plans(), arms, results) };
}

/// [`run_compiled_group`] for arms described one by one, which a fan-out's
/// are: one per item, known only at run time. Answers whether every arm
/// completed.
///
/// # Safety
/// As for [`run_compiled_group`].
unsafe fn run_compiled_arms(
    handle: &tokio::runtime::Handle,
    runtime: &Arc<Runtime>,
    form: GroupForm<'_>,
    limit: Option<usize>,
    arm_plans: &[ArmPlan],
    arms: &[(CompiledArm, *const i64)],
    results: *mut i64,
) -> bool {
    let bodies: Vec<Box<dyn FnOnce() -> i64>> = arms
        .iter()
        .map(|&(arm, env)| {
            Box::new(move || {
                let mut out = 0i64;
                // SAFETY: the caller hands a compiled arm and the environment it reads (this
                // function's contract), and `out` is a live local. The environment is the
                // caller's and outlives this call: `run_group` runs only inside this function,
                // and `run_arms` returns only once every arm it started has ended.
                unsafe { arm(env, &mut out) };
                out
            }) as Box<dyn FnOnce() -> i64>
        })
        .collect();
    let run = run_group(handle, runtime, form, limit, arm_plans, bodies, compiled_outcome);
    let mut failure = None;
    for (index, arm) in run.arms.into_iter().enumerate() {
        let bits = match arm {
            Some(mut ended) if run.outcomes[index] == ArmOutcome::Completed => {
                let _ = ended.failure.take();
                ended.value
            }
            Some(mut ended) => {
                if failure.is_none() {
                    failure = ended.failure.take();
                }
                0
            }
            None => 0,
        };
        // SAFETY: the caller gives room for one result per arm (this function's contract),
        // and `run.arms` has one entry per arm of `arms`, so `index` is in bounds.
        unsafe { results.add(index).write(bits) };
    }
    if let Some(failure) = failure {
        super::outage::raise_outage(failure);
        false
    } else if run.cancelled {
        super::outage::hold_cancellation("corvid: a parallel arm beside the one running this group failed".to_string());
        false
    } else {
        true
    }
}

extern "C" {
    fn corvid_list_new(capacity: i64, info: *const std::ffi::c_void) -> *mut std::ffi::c_void;
    fn corvid_list_append(list: *mut std::ffi::c_void, slot: i64);
    fn corvid_list_slots(payload: u64) -> *const u64;
    fn corvid_release(payload: *const u8);
}

/// Runs a `parallel for` from native code:
/// `arm` once per item of `items`, at most `limit` at a time, and answers
/// a new list of the results in input order.
///
/// Each item's arm reads the environment `env` (`env_len` slots: the
/// locals the body reads) with the item in slot `item_slot`. The limit is
/// held to 1 to 256, and under a budget the whole fan-out's worst case
/// must fit what is left before any item starts, with the interpreter's
/// reasons; neither is an outage, so either stops the program. A failed
/// item's outage is raised in the caller's slot, as a failed arm's is;
/// the answer is then null, which nothing reads, and the results of the
/// items that completed are let go.
///
/// # Safety
/// `plan` and `plan_len` describe the compiler's read-only plan text, of
/// form `fan_out` with one arm, the body's worst case; `env` holds
/// `env_len` slots; `items` is a live native list; `results_info` is the
/// type information of the list of results.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn corvid_parallel_for(
    plan: *const u8,
    plan_len: i64,
    arm: CompiledArm,
    env: *const i64,
    env_len: i64,
    item_slot: i64,
    items: *const std::ffi::c_void,
    limit: i64,
    results_info: *const std::ffi::c_void,
    results_counted: i64,
) -> *mut std::ffi::c_void {
    // SAFETY: `plan` and `plan_len` describe the compiler's read-only plan text, which lives
    // for the whole program, as this function's `# Safety` requires.
    let plan = unsafe { cached_group_plan(plan, plan_len) };
    if !(1..=corvid_types::FAN_OUT_MAX_LIMIT).contains(&limit) {
        super::outage::fail(format!("corvid: {}", crate::parallel_group::fan_out_limit_message(limit)), None);
        return std::ptr::null_mut();
    }
    // SAFETY: `items` is a live native list (this function's contract), and every list
    // payload begins with its length as an `i64`.
    let count = unsafe { *(items as *const i64) }.max(0) as usize;
    let body = plan.arms.first().unwrap_or_else(|| panic!("internal compiler error: a native fan-out's plan names no body"));
    // Under a budget, the whole fan-out's worst case must fit what is
    // left before any item starts, exactly, as on the interpreter.
    if let Some(remaining) = crate::observation_handles::budget_left() {
        let per_item = body
            .cost_exact
            .as_deref()
            .and_then(|text| corvid_decimal::Decimal::parse(text).ok())
            .unwrap_or_else(|| panic!("internal compiler error: a native fan-out's plan has no exact cost"));
        let worst = per_item.checked_mul(&corvid_decimal::Decimal::from_int(i64::try_from(count).unwrap_or(i64::MAX)));
        if worst.map_or(true, |worst| worst > remaining) {
            let message = crate::parallel_group::fan_out_over_budget_message(count, per_item.to_float(), remaining.to_float());
            super::outage::fail(format!("corvid: {message}"), None);
            return std::ptr::null_mut();
        }
    }
    let var = plan.var.as_deref().unwrap_or("item");
    let arm_plans: Vec<ArmPlan> =
        (0..count).map(|index| ArmPlan { name: format!("{var}[{index}]"), cost: body.cost, reversible: body.reversible }).collect();
    // One environment per item: the shared locals, with the item in its slot.
    // SAFETY: `env` holds `env_len` slots (this function's contract); compiled code passes
    // the address of a stack slot of at least one word, so it is never null, even when
    // `env_len` is 0. The slice is only read, and only while this call runs.
    let shared = unsafe { std::slice::from_raw_parts(env, env_len.max(0) as usize) };
    // SAFETY: `items` is a live native list (this function's contract);
    // `corvid_list_slots` reads its header to find its slots, inline or grown.
    let slots = unsafe { corvid_list_slots(items as u64) };
    let environments: Vec<Vec<i64>> = (0..count)
        .map(|index| {
            let mut own = shared.to_vec();
            // A body that never reads its item has no slot for it.
            if let Ok(slot) = usize::try_from(item_slot) {
                // SAFETY: `index` is below the list's length, so it addresses a slot the list
                // holds. Every slot is read here, before any arm runs, so nothing an arm does
                // to the list can move them first.
                own[slot] = unsafe { *slots.add(index) } as i64;
            }
            own
        })
        .collect();
    let arms: Vec<(CompiledArm, *const i64)> = environments.iter().map(|own| (arm, own.as_ptr())).collect();
    let mut results = vec![0i64; count];
    let state = super::state::bridge();
    let runtime = state.corvid_runtime();
    // SAFETY: each pair is the compiled arm this function was handed and one environment
    // of `environments`, which outlives the call, and `results` holds one `i64` per arm.
    let completed = unsafe {
        run_compiled_arms(&state.tokio_handle(), &runtime, GroupForm::FanOut { var }, Some(limit as usize), &arm_plans, &arms, results.as_mut_ptr())
    };
    if !completed {
        if results_counted != 0 {
            for bits in results.into_iter().filter(|bits| *bits != 0) {
                // SAFETY: `results_counted` says each result is a counted heap value, and each
                // nonzero entry is one a completed arm returned, owned here and released once.
                unsafe { corvid_release(bits as *const u8) };
            }
        }
        return std::ptr::null_mut();
    }
    // SAFETY: `results_info` is the type information of the list of results (this
    // function's contract), and `count` is a list length, so not negative.
    let list = unsafe { corvid_list_new(count as i64, results_info) };
    for bits in results {
        // SAFETY: `list` is the live list just made, which `corvid_list_append` grows as
        // needed; each result's reference moves into it.
        unsafe { corvid_list_append(list, bits) };
    }
    list
}

/// Runs a `parallel:` block or fan-out from native code. `plan` is the compiler's JSON description of the group;
/// `arms` and `envs` hold one compiled arm and its environment per arm.
///
/// # Safety
/// `plan` and `plan_len` describe the compiler's read-only plan text;
/// `arms`, `envs` and `results` each hold `count` entries.
#[no_mangle]
pub unsafe extern "C" fn corvid_parallel_run(
    plan: *const u8,
    plan_len: i64,
    count: i64,
    arms: *const CompiledArm,
    envs: *const *const i64,
    results: *mut i64,
) {
    // SAFETY: `plan` and `plan_len` describe the compiler's read-only plan text, which lives
    // for the whole program, as this function's `# Safety` requires.
    let plan = unsafe { cached_group_plan(plan, plan_len) };
    let count = count.max(0) as usize;
    let arms: Vec<(CompiledArm, *const i64)> =
        // SAFETY: `arms` and `envs` each hold `count` entries (this function's contract), and
        // `index` is below `count`.
        (0..count).map(|index| unsafe { (*arms.add(index), *envs.add(index)) }).collect();
    let state = super::state::bridge();
    let runtime = state.corvid_runtime();
    // SAFETY: each pair is a compiled arm and the environment compiled code made for it,
    // live in the caller's frame for this call, and `results` holds `count` entries.
    unsafe { run_compiled_group(&state.tokio_handle(), &runtime, &plan, &arms, results) };
}

/// Group plans live in the program's read-only data, so their address
/// identifies them; each is parsed once.
///
/// # Safety
/// `plan` must point to `plan_len` bytes that stay valid and unchanged for
/// the rest of the program, as the compiler's read-only data does; a plan
/// at a reused address would be answered with the plan parsed before.
unsafe fn cached_group_plan(plan: *const u8, plan_len: i64) -> Arc<CompiledGroupPlan> {
    static PLANS: OnceLock<Mutex<HashMap<usize, Arc<CompiledGroupPlan>>>> = OnceLock::new();
    let plans = PLANS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut plans = plans.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    plans
        .entry(plan as usize)
        .or_insert_with(|| {
            // SAFETY: `plan` points to `plan_len` bytes that stay valid for the program, as
            // this function's `# Safety` requires.
            let bytes = unsafe { std::slice::from_raw_parts(plan, plan_len as usize) };
            let text = std::str::from_utf8(bytes).expect("the compiler writes group plans as UTF-8");
            Arc::new(CompiledGroupPlan::from_text(text).unwrap_or_else(|reason| {
                panic!("internal compiler error: a native parallel group's plan does not read back: {reason}")
            }))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::super::arm_scheduler::wait;
    use super::*;
    use crate::llm::TokenUsage;
    use crate::observation_handles::{begin_observation, cost_usd_for_handle, record_llm_usage};
    use crate::tracing::Tracer;
    use std::time::Duration;

    fn tokio() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
    }

    fn plan(name: &str) -> ArmPlan {
        ArmPlan { name: name.to_string(), cost: 0.0, reversible: true }
    }

    /// The host events in a trace file, by name, with each one's arm name
    /// where it has one.
    fn host_events(path: &std::path::Path) -> Vec<String> {
        corvid_trace_schema::read_events_from_path(path)
            .expect("the trace")
            .into_iter()
            .filter_map(|event| match event {
                corvid_trace_schema::TraceEvent::HostEvent { name, payload, .. } => {
                    let arm = payload.get("name").or_else(|| payload.get("arm")).and_then(|n| n.as_str()).map(str::to_string);
                    Some(match arm {
                        Some(arm) => format!("{name} {arm}"),
                        None => name,
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// Live fan-out progress in native code: with one arm held open
    /// and the other finished, a watcher on another thread sees one of two
    /// finished before the held arm is released, and the join closes the
    /// group with both.
    #[test]
    fn a_native_group_reports_a_finished_arm_before_the_join() {
        // A group writes the process-wide outage state, so it runs alone.
        let _serial = super::super::outage::tests_serial();
        use crate::run_progress::RunProgress;
        let rt = tokio();
        let handle = rt.handle().clone();
        let progress = RunProgress::new("r-native");
        let runtime = Arc::new(Runtime::builder().build().with_run_progress(progress.clone()));
        let release = Arc::new(tokio::sync::Notify::new());
        let watcher = {
            let progress = progress.clone();
            let release = release.clone();
            std::thread::spawn(move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                let seen = loop {
                    let snapshot = progress.snapshot();
                    if let Some(group) = snapshot.groups.first().filter(|group| group.completed == 1) {
                        break Some((group.total, group.running, group.completed, group.closed));
                    }
                    if std::time::Instant::now() > deadline {
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                };
                release.notify_one();
                seen
            })
        };
        let held = {
            let handle = handle.clone();
            let release = release.clone();
            Box::new(move || {
                wait(&handle, async move { release.notified().await });
                1_i64
            }) as Box<dyn FnOnce() -> i64>
        };
        let quick = Box::new(|| 2_i64) as Box<dyn FnOnce() -> i64>;
        let run = run_group(&handle, &runtime, GroupForm::Block, None, &[plan("held"), plan("quick")], vec![held, quick], |_| ArmOutcome::Completed);
        assert_eq!(watcher.join().unwrap(), Some((2, 1, 1, false)), "one of two finished while the other was held");
        assert_eq!(run.outcomes, [ArmOutcome::Completed, ArmOutcome::Completed]);
        let last = progress.snapshot().groups[0].clone();
        assert_eq!((last.completed, last.running, last.closed), (2, 0, true));
    }

    /// Live progress of a native fan-out: the group is labelled as
    /// the interpreter labels it, and with the first item held open under
    /// `at most 2`, a watcher sees the other two of three finish, one after
    /// the other in the second slot, before the held item is released.
    #[test]
    fn a_native_fan_out_reports_its_items_as_they_finish() {
        // A group writes the process-wide outage state, so it runs alone.
        let _serial = super::super::outage::tests_serial();
        use crate::run_progress::RunProgress;
        let rt = tokio();
        let handle = rt.handle().clone();
        let progress = RunProgress::new("r-native-fan-out");
        let runtime = Arc::new(Runtime::builder().build().with_run_progress(progress.clone()));
        let release = Arc::new(tokio::sync::Notify::new());
        let watcher = {
            let progress = progress.clone();
            let release = release.clone();
            std::thread::spawn(move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                let seen = loop {
                    let snapshot = progress.snapshot();
                    if let Some(group) = snapshot.groups.first().filter(|group| group.completed == 2) {
                        break Some((group.label.clone(), group.total, group.running, group.completed, group.closed));
                    }
                    if std::time::Instant::now() > deadline {
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                };
                release.notify_one();
                seen
            })
        };
        let held = {
            let handle = handle.clone();
            let release = release.clone();
            Box::new(move || {
                wait(&handle, async move { release.notified().await });
                1_i64
            }) as Box<dyn FnOnce() -> i64>
        };
        let quick = |answer: i64| Box::new(move || answer) as Box<dyn FnOnce() -> i64>;
        let plans = [plan("lead[0]"), plan("lead[1]"), plan("lead[2]")];
        let run = run_group(&handle, &runtime, GroupForm::FanOut { var: "lead" }, Some(2), &plans, vec![held, quick(2), quick(3)], |_| ArmOutcome::Completed);
        assert_eq!(
            watcher.join().unwrap(),
            Some(("parallel for lead".to_string(), 3, 1, 2, false)),
            "two of three finished while the first was held"
        );
        assert_eq!(run.outcomes, [ArmOutcome::Completed, ArmOutcome::Completed, ArmOutcome::Completed]);
        let last = progress.snapshot().groups[0].clone();
        assert_eq!((last.completed, last.running, last.closed), (3, 0, true));
    }

    /// Two arms, the second finishing first: each arm's steps land in its own
    /// buffer, and the trace reads in arm order. Each arm's model spend is
    /// charged to the code that started the group, and recorded per arm.
    #[test]
    fn a_group_reads_in_arm_order_and_charges_each_arms_spend() {
        // A group writes the process-wide outage state, so it runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let handle = rt.handle().clone();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("group.jsonl");
        let runtime = Arc::new(Runtime::builder().tracer(Tracer::open_path(&path, "r-native-group")).build());
        let body = |handle: &tokio::runtime::Handle, arm: &'static str, ms: u64, cost: f64| {
            let handle = handle.clone();
            Box::new(move || {
                wait(&handle, async move { tokio::time::sleep(Duration::from_millis(ms)).await });
                record_llm_usage(TokenUsage { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15, cache_read_tokens: 0, cache_write_tokens: 0 }, corvid_decimal::Decimal::from_float(cost).unwrap());
                super::super::state::current_arm_runtime()
                    .expect("an arm runs with its own runtime")
                    .emit_host_event("step", serde_json::json!({ "arm": arm }));
                arm.len() as i64
            }) as Box<dyn FnOnce() -> i64>
        };
        let outer = begin_observation(None);
        let run = run_group(
            &handle,
            &runtime,
            GroupForm::Block,
            None,
            &[plan("a"), plan("b")],
            vec![body(&handle, "a", 80, 0.25), body(&handle, "b", 10, 0.5)],
            |_| ArmOutcome::Completed,
        );
        let charged = cost_usd_for_handle(outer.finish()).expect("the outer observation");
        assert_eq!(run.outcomes, [ArmOutcome::Completed, ArmOutcome::Completed]);
        assert!(!run.cancelled);
        assert_eq!(charged, 0.75, "both arms' spend reaches the code around the group");
        drop(runtime);
        assert_eq!(
            host_events(&path),
            [
                "parallel.scheduled",
                "parallel.branch.started a",
                "step a",
                "parallel.branch.finished a",
                "parallel.branch.started b",
                "step b",
                "parallel.branch.finished b",
                "parallel.outcomes",
            ]
        );
    }

    /// A model call records its usage while its future is polled, which
    /// happens in the scheduler's wait, not on the arm. The arm's own
    /// observations are in place for that poll, so each arm's spend is its
    /// own and the code around the group is charged the sum once.
    #[test]
    fn usage_recorded_while_an_arms_call_is_polled_is_that_arms() {
        // A group writes the process-wide outage state, so it runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let handle = rt.handle().clone();
        let runtime = Arc::new(Runtime::builder().build());
        let calls_model = |handle: &tokio::runtime::Handle, ms: u64, cost: f64| {
            let handle = handle.clone();
            Box::new(move || {
                wait(&handle, async move {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    // As `llm_dispatch` does, inside the call's future.
                    record_llm_usage(
                        TokenUsage { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15, cache_read_tokens: 0, cache_write_tokens: 0 },
                        corvid_decimal::Decimal::from_float(cost).unwrap(),
                    );
                });
                0i64
            }) as Box<dyn FnOnce() -> i64>
        };
        let outer = begin_observation(None);
        let run = run_group(
            &handle,
            &runtime,
            GroupForm::Block,
            None,
            &[plan("a"), plan("b")],
            vec![calls_model(&handle, 40, 0.25), calls_model(&handle, 10, 0.5)],
            |_| ArmOutcome::Completed,
        );
        let charged = cost_usd_for_handle(outer.finish()).expect("the outer observation");
        let spends: Vec<f64> = run.arms.iter().map(|arm| arm.as_ref().unwrap().spend.cost_usd()).collect();
        assert_eq!(spends, [0.25, 0.5], "each arm's spend is its own");
        assert_eq!(charged, 0.75, "the code around the group is charged the sum, once");
    }

    /// One at a time, the first arm fails: the second never starts, is
    /// recorded cancelled, and the group is failed, not cancelled.
    #[test]
    fn a_failure_keeps_the_arms_after_it_from_starting() {
        // A group writes the process-wide outage state, so it runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let handle = rt.handle().clone();
        let runtime = Arc::new(Runtime::builder().build());
        let started = Rc::new(std::cell::Cell::new(0));
        let body = |value: i64| {
            let started = started.clone();
            Box::new(move || {
                started.set(started.get() + 1);
                value
            }) as Box<dyn FnOnce() -> i64>
        };
        let run = run_group(
            &handle,
            &runtime,
            GroupForm::FanOut { var: "n" },
            Some(1),
            &[plan("n[0]"), plan("n[1]")],
            vec![body(-1), body(2)],
            |ended| if ended.value < 0 { ArmOutcome::Errored } else { ArmOutcome::Completed },
        );
        assert_eq!(started.get(), 1);
        assert_eq!(run.outcomes, [ArmOutcome::Errored, ArmOutcome::Cancelled]);
        assert!(run.arms[1].is_none());
        assert!(!run.cancelled, "a failed group is not a cancelled one");
    }

    /// How native code ends an arm: a held cancellation, then a failure,
    /// then its value.
    fn native_outcome(ended: &ArmEnded<i64>) -> ArmOutcome {
        if ended.cancelled {
            ArmOutcome::Cancelled
        } else if ended.value < 0 || ended.outage().is_some() {
            ArmOutcome::Errored
        } else {
            ArmOutcome::Completed
        }
    }

    /// An arm that calls a tool, a millisecond at a time, as a compiled loop
    /// over a tool call does: it asks the gate before each call, and when
    /// told to stop it returns at once, as compiled code's early return
    /// does. It records whether a `try` could have taken what it holds.
    fn calls_tools(handle: &tokio::runtime::Handle, first_reversible: bool, try_saw: Rc<std::cell::Cell<Option<bool>>>) -> Box<dyn FnOnce() -> i64> {
        let handle = handle.clone();
        Box::new(move || {
            for call in 0..1000 {
                let reversible = call > 0 || first_reversible;
                if !super::super::before_tool_call("tick", reversible) {
                    try_saw.set(Some(super::super::outage::corvid_outage_pending_for(0) == 1));
                    assert_eq!(super::super::outage::corvid_outage_pending(), 1, "the arm unwinds");
                    return 0;
                }
                wait(&handle, async { tokio::time::sleep(Duration::from_millis(1)).await });
            }
            1
        })
    }

    /// An arm that asks a model, a millisecond at a time, as compiled code
    /// does before each prompt: it asks the gate before each call, and when
    /// told to stop it returns at once.
    fn asks_models(handle: &tokio::runtime::Handle) -> Box<dyn FnOnce() -> i64> {
        let handle = handle.clone();
        Box::new(move || {
            for _ in 0..1000 {
                if !super::super::before_model_call("answer") {
                    assert_eq!(super::super::outage::corvid_outage_pending(), 1, "the arm unwinds");
                    return 0;
                }
                wait(&handle, async { tokio::time::sleep(Duration::from_millis(1)).await });
            }
            1
        })
    }

    fn fails_after(handle: &tokio::runtime::Handle, ms: u64) -> Box<dyn FnOnce() -> i64> {
        let handle = handle.clone();
        Box::new(move || {
            wait(&handle, async move { tokio::time::sleep(Duration::from_millis(ms)).await });
            -1
        })
    }

    /// A sibling's failure stops an arm at its next model call, as on the
    /// interpreter: a model call undoes nothing, so no step lets it go on.
    /// Before, native code asked no gate before a model call, and the arm
    /// went on asking.
    #[test]
    fn a_failure_stops_an_arm_at_its_next_model_call() {
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let handle = rt.handle().clone();
        let runtime = Arc::new(Runtime::builder().build());
        let run = run_group(
            &handle,
            &runtime,
            GroupForm::Block,
            None,
            &[plan("a"), plan("b")],
            vec![fails_after(&handle, 20), asks_models(&handle)],
            native_outcome,
        );
        assert_eq!(run.outcomes, [ArmOutcome::Errored, ArmOutcome::Cancelled]);
        assert_eq!(run.arms[1].as_ref().map(|arm| arm.value), Some(0), "the arm stopped before its last call");
        assert_eq!(super::super::outage::corvid_outage_pending(), 0, "the cancellation stays with the arm");
    }

    /// A sibling's failure stops a reversible arm at its next tool call: it
    /// unwinds holding a cancellation that no `try` takes, its outcome is
    /// cancelled, and it never reached its thousandth call.
    #[test]
    fn a_failure_stops_a_reversible_arm_at_its_next_tool_call() {
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let handle = rt.handle().clone();
        let runtime = Arc::new(Runtime::builder().build());
        let try_saw = Rc::new(std::cell::Cell::new(None));
        let run = run_group(
            &handle,
            &runtime,
            GroupForm::Block,
            None,
            &[plan("a"), plan("b")],
            vec![fails_after(&handle, 20), calls_tools(&handle, true, try_saw.clone())],
            native_outcome,
        );
        assert_eq!(run.outcomes, [ArmOutcome::Errored, ArmOutcome::Cancelled]);
        assert_eq!(run.arms[1].as_ref().map(|arm| arm.value), Some(0), "the arm stopped before its last call");
        assert_eq!(try_saw.get(), Some(false), "a `try` inside the arm does not take a cancellation");
        assert_eq!(super::super::outage::corvid_outage_pending(), 0, "the cancellation stays with the arm");
    }

    /// An arm whose first call is non-reversible is past the boundary, so the
    /// sibling's failure never stops it: it makes every call and completes.
    #[test]
    fn an_arm_past_a_non_reversible_call_runs_to_completion() {
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let handle = rt.handle().clone();
        let runtime = Arc::new(Runtime::builder().build());
        let try_saw = Rc::new(std::cell::Cell::new(None));
        let run = run_group(
            &handle,
            &runtime,
            GroupForm::Block,
            None,
            &[plan("a"), plan("b")],
            vec![fails_after(&handle, 20), calls_tools(&handle, false, try_saw.clone())],
            native_outcome,
        );
        assert_eq!(run.outcomes, [ArmOutcome::Errored, ArmOutcome::Completed]);
        assert_eq!(try_saw.get(), None, "it was never stopped");
    }

    /// # Safety
    /// `env` must point to one readable `i64` and `out` to a writable one.
    unsafe extern "C" fn adds_seven(env: *const i64, out: *mut i64) {
        // SAFETY: `env` and `out` are as this function's `# Safety` requires; each test passes
        // a live local as `env`, and `run_compiled_arms` passes its own `out`.
        unsafe { out.write(env.read() + 7) };
    }

    /// # Safety
    /// `out` must point to a writable `i64`.
    unsafe extern "C" fn fails(_env: *const i64, out: *mut i64) {
        super::super::outage::fail(
            "corvid: `lookup`: the service is down".to_string(),
            Some(super::super::outage::Caught::new(corvid_ast::FailureKind::Tool, "lookup", "the service is down")),
        );
        // SAFETY: `out` is writable, as this function's `# Safety` requires; `run_compiled_arms`
        // passes its own local.
        unsafe { out.write(0) };
    }

    fn block_plan(names: &[&str]) -> CompiledGroupPlan {
        let arms: Vec<String> = names.iter().map(|n| format!(r#"{{"name":"{n}","cost":0.0,"reversible":true}}"#)).collect();
        CompiledGroupPlan::from_text(&format!(r#"{{"form":"block","arms":[{}]}}"#, arms.join(","))).unwrap()
    }

    /// Two compiled arms read their environments and write their results;
    /// nothing is held after.
    #[test]
    fn compiled_arms_write_their_results() {
        let _serial = super::super::outage::tests_serial();
        let rt = tokio();
        let runtime = Arc::new(Runtime::builder().build());
        let (one, two) = (35i64, 0i64);
        let arms: [(CompiledArm, *const i64); 2] = [(adds_seven, &one), (adds_seven, &two)];
        let mut results = [0i64; 2];
        // SAFETY: both arms are `adds_seven` with a live local as their environment, and
        // `results` has room for two.
        unsafe { run_compiled_group(rt.handle(), &runtime, &block_plan(&["a", "b"]), &arms, results.as_mut_ptr()) };
        assert_eq!(results, [42, 7]);
        assert_eq!(super::super::outage::corvid_outage_pending(), 0);
    }

    /// An arm's outage becomes the group's: it is raised whole in the code
    /// that ran the group, where a `try` can take it.
    #[test]
    fn a_failed_arm_raises_its_outage_in_the_caller() {
        let _serial = super::super::outage::tests_serial();
        super::super::outage::corvid_outage_catching();
        let rt = tokio();
        let runtime = Arc::new(Runtime::builder().build());
        let one = 1i64;
        let arms: [(CompiledArm, *const i64); 2] = [(adds_seven, &one), (fails, std::ptr::null())];
        let mut results = [0i64; 2];
        // SAFETY: `adds_seven` gets a live local; `fails` never reads its null environment;
        // `results` has room for two.
        unsafe { run_compiled_group(rt.handle(), &runtime, &block_plan(&["a", "b"]), &arms, results.as_mut_ptr()) };
        assert_eq!(results, [8, 0]);
        assert_eq!(super::super::outage::corvid_outage_pending_for(0), 1, "a `try` around the group takes it");
        super::super::outage::corvid_outage_clear();
    }

    #[test]
    fn a_plan_names_its_form() {
        assert!(CompiledGroupPlan::from_text(r#"{"form":"fan_out","arms":[]}"#).is_err(), "a fan-out names its item");
        assert!(CompiledGroupPlan::from_text(r#"{"form":"loop","arms":[]}"#).is_err());
        let plan = CompiledGroupPlan::from_text(r#"{"form":"fan_out","var":"doc","limit":8,"arms":[]}"#).unwrap();
        assert_eq!((plan.form(), plan.limit), (GroupForm::FanOut { var: "doc" }, Some(8)));
    }
}
