//! The rules for arms that run at once, a `parallel:` block's named calls
//! or a fan-out's items, in one place for every tier that runs them.
//!
//! The interpreter drives these with futures, and native code will drive
//! them with coroutines ([native parallel arms](../../../docs/proposals/native-parallel-arms.md)).
//! Both ask the same two questions of the same code:
//!
//! - [`ArmGate::before_dispatch`], at every tool call an arm makes: may the
//!   arm go on? Replay stops a recorded-cancelled arm at its recorded call.
//!   Live, an arm stops when a sibling failed and it has done nothing that
//!   cannot be undone. An arm past a non-reversible step is never stopped.
//! - [`ArmGroup`], for the group: it writes the records
//!   ([`crate::parallel_events`]), turns cancellation on at the first real
//!   failure, and reports every arm's outcome at the join.
//!
//! Each arm's actual cost is charged at the join, in arm order, by the
//! caller, which owns the budget.
//!
//! Groups nest: an arm can call an agent whose body runs a group of its
//! own. A nested arm's gate knows the arm it runs inside. Cancellation
//! reaches down: when the enclosing arm's group is cancelled, the nested
//! arms stop at their next tool call too, unless they are past a
//! non-reversible step. Crossing reaches up: a nested arm that dispatches a
//! non-reversible tool marks every enclosing arm as past one, so none of
//! them is cancelled with the step half-done around it.

use crate::parallel_events::{PARALLEL_BRANCH_FINISHED, PARALLEL_BRANCH_STARTED, PARALLEL_OUTCOMES, PARALLEL_SCHEDULED};
use crate::Runtime;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// Public Corvid guarantee id the gate enforces:
/// `parallel.cancellation_reversibility`. Recorded in each group's
/// closing record and rendered in `core-semantics.md`.
pub const GUARANTEE_ID_PARALLEL_CANCELLATION_REVERSIBILITY: &str = "parallel.cancellation_reversibility";

/// The source form the arms come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupForm<'a> {
    /// A `parallel:` block: one arm per named call.
    Block,
    /// A fan-out, `parallel for <var> in ...`: one arm per item.
    FanOut { var: &'a str },
}

impl GroupForm<'_> {
    fn tag(&self) -> &'static str {
        match self {
            GroupForm::Block => "block",
            GroupForm::FanOut { .. } => "fan_out",
        }
    }

    /// The group's name in lineage: what the source says.
    fn label(&self) -> String {
        match self {
            GroupForm::Block => "parallel".to_string(),
            GroupForm::FanOut { var } => format!("parallel for {var}"),
        }
    }
}

/// One arm as the group is planned: its name in the trace and the worst
/// case of what it can reach.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmPlan {
    pub name: String,
    /// The summed worst-case cost of the tools and prompts it can reach.
    pub cost: f64,
    /// Whether every tool it can reach is reversible.
    pub reversible: bool,
}

/// How one arm ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmOutcome {
    Completed,
    /// A real failure: it fails the group and cancels the rest.
    Errored,
    /// Stopped, or never started, because a sibling failed.
    Cancelled,
}

impl ArmOutcome {
    pub fn tag(self) -> &'static str {
        match self {
            ArmOutcome::Completed => "completed",
            ArmOutcome::Errored => "errored",
            ArmOutcome::Cancelled => "cancelled",
        }
    }
}

/// Why an arm, or a run's own code, must stop before its next call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopCause {
    /// A sibling arm of its group, or of a group it runs inside, failed.
    SiblingFailed,
    /// The person who started the run cancelled it (cancel a run CR-1).
    /// Nothing failed.
    PersonStopped,
}

/// The answer [`ArmGate::before_dispatch`] gives an arm that must stop
/// before its next tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmStopped;

/// One arm's view of its group, asked at every tool call the arm makes.
#[derive(Debug)]
pub struct ArmGate {
    /// The group's cancellation, shared by every arm of the group.
    cancel: Arc<AtomicBool>,
    /// Set the moment the arm dispatches a non-reversible tool; from then
    /// on it is never cancelled.
    crossed: AtomicBool,
    /// The tool calls the arm has dispatched.
    dispatches: AtomicUsize,
    /// Replay: the arm was recorded cancelled after this many calls.
    replay_stop_after: Option<usize>,
    /// The arm this arm's group runs inside, when groups nest.
    enclosing: Option<Arc<ArmGate>>,
    /// This arm's group and index in a watched run, so a group nested inside
    /// it names its parent (live fan-out progress FP-1).
    progress_slot: Option<crate::run_progress::GroupParent>,
    /// The whole run's gate, at the top of every chain (cancel a run CR-1).
    /// A branch past a non-reversible step does not mark it, so cancelling
    /// the run still stops every other branch; the run's own code stops at
    /// its next call.
    run_root: bool,
}

impl ArmGate {
    /// Whether the arm may make its next tool call, whose tool is
    /// `reversible` or not. In order: replay stops a recorded-cancelled arm
    /// at its recorded call, before any live state is read; live, an arm the
    /// group cancelled stops unless it is past a non-reversible step. A call
    /// that goes ahead is counted, and a non-reversible one marks the arm
    /// past the boundary before it is dispatched: once it is in flight,
    /// cancelling could not undo it.
    pub fn before_dispatch(&self, reversible: bool) -> Result<(), ArmStopped> {
        if let Some(limit) = self.replay_stop_after {
            if self.dispatches.load(Ordering::SeqCst) >= limit {
                return Err(ArmStopped);
            }
        }
        if self.is_cancelled() {
            return Err(ArmStopped);
        }
        self.dispatches.fetch_add(1, Ordering::SeqCst);
        if !reversible {
            let mut arm = Some(self);
            while let Some(gate) = arm.filter(|gate| !gate.run_root) {
                gate.crossed.store(true, Ordering::SeqCst);
                arm = gate.enclosing.as_deref();
            }
        }
        Ok(())
    }

    /// The gate of a whole run whose cancellation `cancel` holds (cancel a
    /// run CR-1): every arm the run schedules runs inside it.
    pub fn for_run(cancel: Arc<AtomicBool>) -> Arc<ArmGate> {
        Arc::new(ArmGate {
            cancel,
            crossed: AtomicBool::new(false),
            dispatches: AtomicUsize::new(0),
            replay_stop_after: None,
            enclosing: None,
            progress_slot: None,
            run_root: true,
        })
    }

    /// Whether this arm must stop: its group, or the group of an arm it runs
    /// inside, was cancelled, and that arm has done nothing that cannot be
    /// undone. As crossing reaches up, an arm past a non-reversible step
    /// has every enclosing arm past one too, so it is never stopped.
    pub fn is_cancelled(&self) -> bool {
        self.stop_cause().is_some()
    }

    /// Why this arm must stop, if it must ([`ArmGate::is_cancelled`]): a
    /// run's gate is cancelled only by the person who started the run, and
    /// any other gate only by a failure in its group.
    pub fn stop_cause(&self) -> Option<StopCause> {
        let mut arm = Some(self);
        let mut crossed_below = false;
        while let Some(gate) = arm {
            crossed_below |= gate.crossed.load(Ordering::SeqCst);
            // A run's gate stops whatever has not crossed a non-reversible
            // step inside it; another gate, its own arms unless crossed.
            let stops = if gate.run_root { !crossed_below } else { !gate.crossed.load(Ordering::SeqCst) };
            if gate.cancel.load(Ordering::SeqCst) && stops {
                return Some(if gate.run_root { StopCause::PersonStopped } else { StopCause::SiblingFailed });
            }
            arm = gate.enclosing.as_deref();
        }
        None
    }

    /// Whether the arm dispatched a non-reversible tool.
    pub fn crossed_irreversible(&self) -> bool {
        self.crossed.load(Ordering::SeqCst)
    }

    /// The tool calls the arm dispatched.
    pub fn dispatches(&self) -> usize {
        self.dispatches.load(Ordering::SeqCst)
    }
}

/// A group of arms from the moment it is scheduled to its join.
#[derive(Debug)]
pub struct ArmGroup {
    names: Vec<String>,
    cancel: Arc<AtomicBool>,
    gates: Vec<Arc<ArmGate>>,
    /// The arm this group runs inside, when groups nest.
    enclosing: Option<Arc<ArmGate>>,
    /// The watched run this group reports its progress to, and the group's
    /// ID within it (live fan-out progress FP-1).
    progress: Option<(Arc<crate::run_progress::RunProgress>, String)>,
}

impl ArmGroup {
    /// Schedules a group: records `parallel.scheduled` on `runtime`, with
    /// the group's form, label, `limit` and each arm's worst case, and gives
    /// each arm its gate. On replay the gates stop each recorded-cancelled
    /// arm at its recorded call. `enclosing` is the gate of the arm this
    /// group runs inside, if any.
    pub fn schedule(
        runtime: &Runtime,
        form: GroupForm<'_>,
        limit: Option<usize>,
        arms: &[ArmPlan],
        enclosing: Option<Arc<ArmGate>>,
    ) -> Self {
        let combined_cost: f64 = arms.iter().map(|arm| arm.cost).sum();
        let combined_reversible = arms.iter().all(|arm| arm.reversible);
        runtime.emit_host_event(
            PARALLEL_SCHEDULED,
            serde_json::json!({
                "form": form.tag(),
                "label": form.label(),
                "limit": limit,
                "arm_count": arms.len(),
                "combined_cost": combined_cost,
                "combined_reversible": combined_reversible,
                "arms": arms
                    .iter()
                    .map(|arm| serde_json::json!({
                        "name": arm.name,
                        "cost": arm.cost,
                        "reversible": arm.reversible,
                    }))
                    .collect::<Vec<_>>(),
            }),
        );
        // A watched run learns of the group now, with every branch pending
        // (live fan-out progress FP-1); its parent is the branch of the
        // enclosing group this one runs inside.
        let progress = runtime.run_progress().map(|progress| {
            let parent = enclosing.as_deref().and_then(|gate| gate.progress_slot.clone());
            let group = progress.open_group(parent, form.label(), arms.len());
            (progress.clone(), group)
        });
        let recorded = runtime.replay_next_parallel_outcomes();
        let cancel = Arc::new(AtomicBool::new(false));
        let gates = arms
            .iter()
            .enumerate()
            .map(|(i, arm)| {
                Arc::new(ArmGate {
                    cancel: cancel.clone(),
                    crossed: AtomicBool::new(false),
                    dispatches: AtomicUsize::new(0),
                    replay_stop_after: recorded.as_ref().and_then(|rec| rec.cancelled_arm_dispatch_count(i, &arm.name)),
                    enclosing: enclosing.clone(),
                    progress_slot: progress.as_ref().map(|(_, group)| crate::run_progress::GroupParent { group: group.clone(), index: i }),
                    run_root: false,
                })
            })
            .collect();
        Self { names: arms.iter().map(|arm| arm.name.clone()).collect(), cancel, gates, enclosing, progress }
    }

    /// Arm `index`'s gate, for it to ask at every tool call.
    pub fn gate(&self, index: usize) -> Arc<ArmGate> {
        self.gates[index].clone()
    }

    /// Records the start of arm `index` on the arm's own runtime, whose
    /// trace buffer holds that arm's steps.
    pub fn branch_started(&self, arm_runtime: &Runtime, index: usize) {
        if let Some((progress, group)) = &self.progress {
            progress.branch_started(group, index);
        }
        arm_runtime.emit_host_event(PARALLEL_BRANCH_STARTED, serde_json::json!({ "index": index, "name": self.names[index] }));
    }

    /// Records the end of arm `index` on the arm's own runtime: how it ended
    /// and what it actually spent.
    pub fn branch_finished(&self, arm_runtime: &Runtime, index: usize, outcome: ArmOutcome, cost: f64) {
        // Live, as the branch ends: the trace buffers flush only at the join.
        if let Some((progress, group)) = &self.progress {
            progress.branch_finished(group, index, outcome);
        }
        arm_runtime.emit_host_event(
            PARALLEL_BRANCH_FINISHED,
            serde_json::json!({
                "index": index,
                "name": self.names[index],
                "outcome": outcome.tag(),
                "cost": cost,
            }),
        );
    }

    /// An arm ended. A real failure cancels the arms still running, at
    /// their next tool call, unless they are past a non-reversible step.
    pub fn settle(&self, outcome: ArmOutcome) {
        if outcome == ArmOutcome::Errored {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Whether a failure cancelled the group, or the arm it runs inside:
    /// no further arm starts.
    pub fn cancelled(&self) -> bool {
        self.stop_cause().is_some()
    }

    /// Why no further arm of the group starts, if none does: a failure in
    /// this group, or whatever stopped the arm it runs inside.
    pub fn stop_cause(&self) -> Option<StopCause> {
        if self.cancel.load(Ordering::SeqCst) {
            return Some(StopCause::SiblingFailed);
        }
        self.enclosing.as_deref().and_then(ArmGate::stop_cause)
    }

    /// Whether the group as a whole was cancelled rather than completed or
    /// failed: no arm failed, and at least one was cancelled, which can only
    /// happen when the arm it runs inside was. Such a group has no result,
    /// so its caller stops as a cancelled arm, never with a partial one.
    pub fn was_cancelled(outcomes: &[ArmOutcome]) -> bool {
        !outcomes.contains(&ArmOutcome::Errored) && outcomes.contains(&ArmOutcome::Cancelled)
    }

    /// Records `parallel.outcomes` at the join, on the group's `runtime`:
    /// each arm's outcome and cost, in arm order, whether it crossed a
    /// non-reversible step, and the tool calls it made, which is where
    /// replay stops a cancelled arm.
    pub fn finish(&self, runtime: &Runtime, outcomes: &[(ArmOutcome, f64)]) {
        if let Some((progress, group)) = &self.progress {
            let ends: Vec<ArmOutcome> = outcomes.iter().map(|(outcome, _)| *outcome).collect();
            progress.close_group(group, &ends);
        }
        runtime.emit_host_event(
            PARALLEL_OUTCOMES,
            serde_json::json!({
                "guarantee": GUARANTEE_ID_PARALLEL_CANCELLATION_REVERSIBILITY,
                "arms": self
                    .names
                    .iter()
                    .zip(outcomes)
                    .zip(&self.gates)
                    .map(|((name, (outcome, cost)), gate)| serde_json::json!({
                        "name": name,
                        "outcome": outcome.tag(),
                        "cost": cost,
                        "crossed_irreversible": gate.crossed_irreversible(),
                        "dispatch_count": gate.dispatches(),
                    }))
                    .collect::<Vec<_>>(),
            }),
        );
    }
}

/// Why a `parallel for` whose `at most` limit is out of range does not
/// start, in the words both tiers stop with.
pub fn fan_out_limit_message(limit: i64) -> String {
    format!("the `at most` limit of a `parallel for` is {limit}, outside 1 to {}", corvid_types::FAN_OUT_MAX_LIMIT)
}

/// Why a `parallel for` whose worst case does not fit the budget left
/// does not start, in the words both tiers stop with.
pub fn fan_out_over_budget_message(items: usize, per_item: f64, remaining: f64) -> String {
    format!(
        "this `parallel for` was not started: {items} item(s) at up to ${per_item:.4} each could cost ${:.4}, and ${remaining:.4} of the budget is left",
        items as f64 * per_item
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(cancel: bool, replay_stop_after: Option<usize>) -> ArmGate {
        inside(cancel, replay_stop_after, None)
    }

    fn inside(cancel: bool, replay_stop_after: Option<usize>, enclosing: Option<Arc<ArmGate>>) -> ArmGate {
        ArmGate {
            cancel: Arc::new(AtomicBool::new(cancel)),
            crossed: AtomicBool::new(false),
            dispatches: AtomicUsize::new(0),
            replay_stop_after,
            enclosing,
            progress_slot: None,
            run_root: false,
        }
    }

    /// CR-1: cancelling a run stops each branch that has not crossed a
    /// non-reversible step, though a sibling crossed one; the crossed one
    /// goes on.
    #[test]
    fn cancelling_a_run_stops_every_branch_but_one_past_a_non_reversible_step() {
        let run_cancel = Arc::new(AtomicBool::new(false));
        let run = ArmGate::for_run(run_cancel.clone());
        let crossed = inside(false, None, Some(run.clone()));
        let other = inside(false, None, Some(run.clone()));
        crossed.before_dispatch(false).unwrap();
        run_cancel.store(true, Ordering::SeqCst);
        assert!(!crossed.is_cancelled(), "past a non-reversible step, it goes on");
        assert!(other.is_cancelled(), "the sibling stops, though one branch crossed");
        assert!(run.is_cancelled(), "the run's own code stops at its next call");
    }

    /// A stop the person asked for is told apart from a sibling's failure,
    /// for the run's own code, a branch, and an arm inside a failed one.
    #[test]
    fn a_persons_stop_is_not_a_siblings_failure() {
        let run_cancel = Arc::new(AtomicBool::new(false));
        let run = ArmGate::for_run(run_cancel.clone());
        let branch = inside(false, None, Some(run.clone()));
        assert_eq!(branch.stop_cause(), None);
        run_cancel.store(true, Ordering::SeqCst);
        assert_eq!(run.stop_cause(), Some(StopCause::PersonStopped));
        assert_eq!(branch.stop_cause(), Some(StopCause::PersonStopped));

        let failed = Arc::new(inside(true, None, Some(ArmGate::for_run(Arc::new(AtomicBool::new(false))))));
        let nested = inside(false, None, Some(failed.clone()));
        assert_eq!(failed.stop_cause(), Some(StopCause::SiblingFailed));
        assert_eq!(nested.stop_cause(), Some(StopCause::SiblingFailed), "the arm it runs inside was cancelled by a failure");
    }

    #[test]
    fn cancelling_an_arm_stops_the_arms_nested_inside_it() {
        let outer = Arc::new(gate(false, None));
        let nested = inside(false, None, Some(outer.clone()));
        assert_eq!(nested.before_dispatch(true), Ok(()));
        outer.cancel.store(true, Ordering::SeqCst);
        assert_eq!(nested.before_dispatch(true), Err(ArmStopped));
    }

    #[test]
    fn a_non_reversible_step_inside_shields_every_enclosing_arm() {
        let outer = Arc::new(gate(false, None));
        let nested = inside(false, None, Some(outer.clone()));
        assert_eq!(nested.before_dispatch(false), Ok(()));
        assert!(outer.crossed_irreversible());
        outer.cancel.store(true, Ordering::SeqCst);
        assert_eq!(outer.before_dispatch(true), Ok(()), "the enclosing arm runs to completion");
        assert_eq!(nested.before_dispatch(true), Ok(()));
        assert_eq!(outer.dispatches(), 1, "each arm counts its own calls, as replay reads them");
    }

    #[test]
    fn a_group_with_cancelled_arms_and_no_failure_was_cancelled() {
        use ArmOutcome::*;
        assert!(ArmGroup::was_cancelled(&[Completed, Cancelled]));
        assert!(!ArmGroup::was_cancelled(&[Errored, Cancelled]), "the failure is the result");
        assert!(!ArmGroup::was_cancelled(&[Completed, Completed]));
    }

    #[test]
    fn an_arm_goes_on_until_its_group_is_cancelled() {
        let arm = gate(false, None);
        assert_eq!(arm.before_dispatch(true), Ok(()));
        arm.cancel.store(true, Ordering::SeqCst);
        assert_eq!(arm.before_dispatch(true), Err(ArmStopped));
        assert_eq!(arm.dispatches(), 1, "a stopped call is not counted");
    }

    #[test]
    fn an_arm_past_a_non_reversible_step_is_never_cancelled() {
        let arm = gate(false, None);
        assert_eq!(arm.before_dispatch(false), Ok(()));
        assert!(arm.crossed_irreversible());
        arm.cancel.store(true, Ordering::SeqCst);
        assert_eq!(arm.before_dispatch(true), Ok(()), "it runs to completion");
        assert_eq!(arm.dispatches(), 2);
    }

    #[test]
    fn replay_stops_a_cancelled_arm_at_its_recorded_call() {
        let arm = gate(false, Some(2));
        assert_eq!(arm.before_dispatch(true), Ok(()));
        assert_eq!(arm.before_dispatch(true), Ok(()));
        assert_eq!(arm.before_dispatch(false), Err(ArmStopped), "at the recorded boundary, whatever the live state");
    }

    #[test]
    fn outcome_tags_are_the_recorded_names() {
        let tags: Vec<_> = [ArmOutcome::Completed, ArmOutcome::Errored, ArmOutcome::Cancelled].map(ArmOutcome::tag).into();
        assert_eq!(tags, ["completed", "errored", "cancelled"]);
    }
}
