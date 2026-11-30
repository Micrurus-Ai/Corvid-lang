//! Live progress of one run's fan-out (live fan-out progress FP-1).
//!
//! Every `parallel:` block and `parallel for` loop, on the interpreter and in
//! native code, goes through the shared group lifecycle
//! ([`crate::parallel_group::ArmGroup`]): schedule, branch start, branch
//! finish, join. A run that is being watched carries one [`RunProgress`], and
//! the lifecycle reports to it as the work happens, not when the trace
//! buffers flush at the join, which is too late for a live view.
//!
//! A [`RunProgress`] keeps each group's branches by their original index and
//! publishes a [`ProgressSnapshot`] after every change through a
//! `tokio::sync::watch` channel: a subscriber gets the current snapshot the
//! moment it subscribes, a slow one skips intermediate snapshots rather than
//! holding the work up, and sending never blocks a branch. A snapshot names
//! each group's label and counts only, never a branch's name, payload or cost.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use tokio::sync::watch;

use crate::parallel_group::ArmOutcome;

/// Where a branch is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BranchState {
    Pending,
    Running,
    Completed,
    Errored,
    Cancelled,
}

impl BranchState {
    fn ended(outcome: ArmOutcome) -> Self {
        match outcome {
            ArmOutcome::Completed => BranchState::Completed,
            ArmOutcome::Errored => BranchState::Errored,
            ArmOutcome::Cancelled => BranchState::Cancelled,
        }
    }

    fn is_terminal(self) -> bool {
        !matches!(self, BranchState::Pending | BranchState::Running)
    }
}

/// The branch of an enclosing group that a nested group runs inside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupParent {
    pub group: String,
    pub index: usize,
}

/// The state of a whole run, as a snapshot reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl RunState {
    pub fn is_terminal(self) -> bool {
        self != RunState::Running
    }
}

/// One group's counts. Pending is `total` minus `running` and the three
/// terminal counts. A nested group is its own entry, never summed into its
/// parent's counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupProgress {
    pub id: String,
    pub parent: Option<GroupParent>,
    pub label: String,
    pub total: usize,
    pub running: usize,
    pub completed: usize,
    pub errored: usize,
    pub cancelled: usize,
    pub closed: bool,
}

/// What a subscriber sees: the whole run's progress at one moment. `id`
/// increases with every change within the run, so a client ignores a
/// duplicate or an older one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProgressSnapshot {
    #[serde(skip)]
    pub id: u64,
    pub run: String,
    pub state: RunState,
    pub groups: Vec<GroupProgress>,
}

#[derive(Debug)]
struct Group {
    id: String,
    parent: Option<GroupParent>,
    label: String,
    branches: Vec<BranchState>,
    closed: bool,
}

impl Group {
    fn progress(&self) -> GroupProgress {
        let count = |state: BranchState| self.branches.iter().filter(|branch| **branch == state).count();
        GroupProgress {
            id: self.id.clone(),
            parent: self.parent.clone(),
            label: self.label.clone(),
            total: self.branches.len(),
            running: count(BranchState::Running),
            completed: count(BranchState::Completed),
            errored: count(BranchState::Errored),
            cancelled: count(BranchState::Cancelled),
            closed: self.closed,
        }
    }
}

#[derive(Debug)]
struct State {
    version: u64,
    state: RunState,
    groups: Vec<Group>,
}

/// One run's live fan-out progress. Shared by every runtime the run's
/// branches use, so a nested group reports to the same run.
#[derive(Debug)]
pub struct RunProgress {
    run: String,
    state: Mutex<State>,
    published: watch::Sender<ProgressSnapshot>,
}

impl RunProgress {
    pub fn new(run: impl Into<String>) -> Arc<Self> {
        let run = run.into();
        let first = ProgressSnapshot { id: 0, run: run.clone(), state: RunState::Running, groups: Vec::new() };
        let (published, _) = watch::channel(first);
        Arc::new(Self { run, state: Mutex::new(State { version: 0, state: RunState::Running, groups: Vec::new() }), published })
    }

    pub fn run(&self) -> &str {
        &self.run
    }

    /// The current snapshot, and a receiver that sees every later one, taken
    /// together, so no change falls between reading and subscribing.
    pub fn subscribe(&self) -> watch::Receiver<ProgressSnapshot> {
        self.published.subscribe()
    }

    /// The current snapshot.
    pub fn snapshot(&self) -> ProgressSnapshot {
        self.published.borrow().clone()
    }

    /// A group was scheduled with `total` branches, all pending. Returns its
    /// ID within the run. A group with no branches closes at zero.
    pub fn open_group(&self, parent: Option<GroupParent>, label: String, total: usize) -> String {
        self.change(|state| {
            let id = format!("g{}", state.groups.len() + 1);
            state.groups.push(Group { id: id.clone(), parent, label, branches: vec![BranchState::Pending; total], closed: total == 0 });
            id
        })
    }

    /// Branch `index` of `group` started.
    pub fn branch_started(&self, group: &str, index: usize) {
        self.change(|state| {
            if let Some(branch) = branch_of(state, group, index) {
                if *branch == BranchState::Pending {
                    *branch = BranchState::Running;
                }
            }
        });
    }

    /// Branch `index` of `group` ended with `outcome`. A branch ends once:
    /// a later report of the same branch is ignored.
    pub fn branch_finished(&self, group: &str, index: usize, outcome: ArmOutcome) {
        self.change(|state| {
            if let Some(branch) = branch_of(state, group, index) {
                if !branch.is_terminal() {
                    *branch = BranchState::ended(outcome);
                }
            }
        });
    }

    /// The group joined with `outcomes`, in branch order. Every branch is
    /// reconciled exactly once: one that never reported, as a branch
    /// cancelled before it started, takes its outcome here.
    pub fn close_group(&self, group: &str, outcomes: &[ArmOutcome]) {
        self.change(|state| {
            if let Some(found) = state.groups.iter_mut().find(|candidate| candidate.id == group) {
                for (branch, outcome) in found.branches.iter_mut().zip(outcomes) {
                    if !branch.is_terminal() {
                        *branch = BranchState::ended(*outcome);
                    }
                }
                found.closed = true;
            }
        });
    }

    /// The run ended as `state`, which must be terminal. The final snapshot
    /// carries it, and a subscriber stops there.
    pub fn finish(&self, state: RunState) {
        debug_assert!(state.is_terminal());
        self.change(|current| current.state = state);
    }

    fn change<T>(&self, apply: impl FnOnce(&mut State) -> T) -> T {
        let (result, snapshot) = {
            let mut state = self.state.lock().unwrap();
            let result = apply(&mut state);
            state.version += 1;
            let snapshot = ProgressSnapshot {
                id: state.version,
                run: self.run.clone(),
                state: state.state,
                groups: state.groups.iter().map(Group::progress).collect(),
            };
            (result, snapshot)
        };
        // Outside the lock: sending replaces the value and never waits for a
        // subscriber.
        self.published.send_replace(snapshot);
        result
    }
}

fn branch_of<'s>(state: &'s mut State, group: &str, index: usize) -> Option<&'s mut BranchState> {
    state.groups.iter_mut().find(|candidate| candidate.id == group)?.branches.get_mut(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(snapshot: &ProgressSnapshot, group: usize) -> (usize, usize, usize, usize, usize, bool) {
        let g = &snapshot.groups[group];
        (g.total, g.running, g.completed, g.errored, g.cancelled, g.closed)
    }

    #[test]
    fn a_group_counts_its_branches_as_they_finish_out_of_order() {
        let progress = RunProgress::new("r1");
        let group = progress.open_group(None, "parallel".into(), 3);
        progress.branch_started(&group, 0);
        progress.branch_started(&group, 1);
        progress.branch_finished(&group, 1, ArmOutcome::Completed);
        assert_eq!(counts(&progress.snapshot(), 0), (3, 1, 1, 0, 0, false));
        progress.branch_finished(&group, 0, ArmOutcome::Errored);
        // Branch 2 never started: the join reconciles it as cancelled.
        progress.close_group(&group, &[ArmOutcome::Errored, ArmOutcome::Completed, ArmOutcome::Cancelled]);
        assert_eq!(counts(&progress.snapshot(), 0), (3, 0, 1, 1, 1, true));
    }

    #[test]
    fn a_branch_ends_once() {
        let progress = RunProgress::new("r1");
        let group = progress.open_group(None, "parallel".into(), 1);
        progress.branch_finished(&group, 0, ArmOutcome::Completed);
        progress.branch_finished(&group, 0, ArmOutcome::Errored);
        progress.close_group(&group, &[ArmOutcome::Cancelled]);
        assert_eq!(counts(&progress.snapshot(), 0), (1, 0, 1, 0, 0, true));
    }

    #[test]
    fn nested_groups_are_their_own_entries_and_zero_inputs_close_at_zero() {
        let progress = RunProgress::new("r1");
        let outer = progress.open_group(None, "parallel for doc".into(), 2);
        let inner = progress.open_group(Some(GroupParent { group: outer.clone(), index: 1 }), "parallel".into(), 0);
        let snapshot = progress.snapshot();
        assert_eq!(snapshot.groups[1].parent, Some(GroupParent { group: outer, index: 1 }));
        assert_eq!(counts(&snapshot, 0).0, 2);
        assert_eq!(counts(&snapshot, 1), (0, 0, 0, 0, 0, true));
        assert_eq!(inner, "g2");
    }

    #[test]
    fn a_subscriber_sees_the_current_snapshot_then_the_final_one() {
        let progress = RunProgress::new("r1");
        let group = progress.open_group(None, "parallel".into(), 1);
        let mut receiver = progress.subscribe();
        assert_eq!(receiver.borrow_and_update().groups.len(), 1);
        progress.branch_finished(&group, 0, ArmOutcome::Completed);
        progress.close_group(&group, &[ArmOutcome::Completed]);
        progress.finish(RunState::Succeeded);
        assert!(receiver.has_changed().unwrap());
        let last = receiver.borrow_and_update().clone();
        assert_eq!(last.state, RunState::Succeeded);
        assert!(last.id > 1);
        let json = serde_json::to_value(&last).unwrap();
        assert_eq!(json["state"], "succeeded");
        assert_eq!(json["groups"][0]["completed"], 1);
        assert!(json.get("id").is_none(), "the event id travels as the SSE id, not in the data");
    }
}
