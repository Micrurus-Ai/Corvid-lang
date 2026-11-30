//! Running a group of compiled arms, a `parallel:` block or a fan-out, the
//! way the interpreter runs one (native parallel arms NP-3a).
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

use super::arm_scheduler::{current_gate, run_arms, ArmBody, ArmEnded};
use crate::observation_handles::charge_spend;
use crate::parallel_group::{ArmGroup, ArmOutcome, ArmPlan, GroupForm};
use crate::Runtime;
use std::rc::Rc;
use std::sync::Arc;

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
        group.branch_finished(&arm_runtimes[index], index, outcome, ended.spend.cost_usd);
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
                costs.push((outcome_of(ended), ended.spend.cost_usd));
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

    /// Two arms, the second finishing first: each arm's steps land in its own
    /// buffer, and the trace reads in arm order. Each arm's model spend is
    /// charged to the code that started the group, and recorded per arm.
    #[test]
    fn a_group_reads_in_arm_order_and_charges_each_arms_spend() {
        let rt = tokio();
        let handle = rt.handle().clone();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("group.jsonl");
        let runtime = Arc::new(Runtime::builder().tracer(Tracer::open_path(&path, "r-native-group")).build());
        let body = |handle: &tokio::runtime::Handle, arm: &'static str, ms: u64, cost: f64| {
            let handle = handle.clone();
            Box::new(move || {
                wait(&handle, async move { tokio::time::sleep(Duration::from_millis(ms)).await });
                record_llm_usage(TokenUsage { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15, cache_read_tokens: 0, cache_write_tokens: 0 }, cost);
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

    /// One at a time, the first arm fails: the second never starts, is
    /// recorded cancelled, and the group is failed, not cancelled.
    #[test]
    fn a_failure_keeps_the_arms_after_it_from_starting() {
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
}
