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

use std::sync::atomic::{AtomicBool, Ordering};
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct GroupParent {
    pub group: String,
    pub index: usize,
}

/// The state of a whole run, as a snapshot reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    Succeeded,
    /// The action answered with one of the errors it declares: it did what
    /// it was written to do, and did not do the work asked. Not a failure.
    Returned,
    /// The run did not answer: a fault, a passed limit, a provider down.
    Failed,
    Cancelled,
}

impl RunState {
    pub fn is_terminal(self) -> bool {
        self != RunState::Running
    }

    /// The word a run's state is read as, in `GET /runs/<run>`, its
    /// progress stream and a durable run's stored record. The one place
    /// the words are written: a snapshot serializes through it, `corvid
    /// serve` stores and reads a durable run's end by it, and a built
    /// server's run module calls it rather than repeat a word.
    pub fn word(self) -> &'static str {
        match self {
            RunState::Running => "running",
            RunState::Succeeded => "succeeded",
            RunState::Returned => "returned",
            RunState::Failed => "failed",
            RunState::Cancelled => "cancelled",
        }
    }

    /// The ended state a stored word names, read exactly as it was written:
    /// a record from before `returned` existed says `failed` for a returned
    /// error, and is read `failed`, never guessed at. A word no release
    /// wrote is `None`.
    pub fn ended_from_word(word: &str) -> Option<Self> {
        [RunState::Succeeded, RunState::Returned, RunState::Failed, RunState::Cancelled].into_iter().find(|state| state.word() == word)
    }
}

impl Serialize for RunState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.word())
    }
}

/// One group's counts. Pending is `total` minus `running` and the three
/// terminal counts. A nested group is its own entry, never summed into its
/// parent's counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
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

impl GroupProgress {
    /// How many branches have ended, whatever their outcome.
    pub fn ended(&self) -> usize {
        self.completed + self.errored + self.cancelled
    }
}

/// A run's groups while it has not ended (live fan-out progress FP-4). A
/// durable run that waits on a provider or retries stops by unwinding, which
/// ends its unfinished branches as errored or cancelled; none of them
/// failed, and each runs again. So, until the run ends, a branch counts as
/// finished only once it completed, and a group that closed by unwinding is
/// open. A run that does fail ends, and its final snapshot shows how.
pub fn in_flight(groups: &[GroupProgress]) -> Vec<GroupProgress> {
    groups
        .iter()
        .map(|group| {
            let unwound = group.errored + group.cancelled > 0;
            GroupProgress { errored: 0, cancelled: 0, closed: group.closed && !unwound, ..group.clone() }
        })
        .collect()
}

/// `stored` brought forward by `live`, never back (live fan-out progress
/// FP-4). A durable run that runs again, after a restart, a provider wait or
/// a retry, replays from its journal, so its live groups start again from
/// pending. A group keeps whichever of its two snapshots has more branches
/// completed, so a page reading the run never sees its counts fall. Groups
/// either side lacks are kept, in the order they were first scheduled.
pub fn merge_forward(stored: &[GroupProgress], live: &[GroupProgress]) -> Vec<GroupProgress> {
    let mut merged: Vec<GroupProgress> = stored.to_vec();
    for group in live {
        match merged.iter_mut().find(|kept| kept.id == group.id) {
            Some(kept) if group.completed >= kept.completed => *kept = group.clone(),
            Some(_) => {}
            None => merged.push(group.clone()),
        }
    }
    merged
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
    /// Whether the person who started the run asked to cancel it (cancel a
    /// run CR-1): the run's gate, which every branch it schedules asks.
    cancel: Arc<AtomicBool>,
}

impl RunProgress {
    pub fn new(run: impl Into<String>) -> Arc<Self> {
        let run = run.into();
        let first = ProgressSnapshot { id: 0, run: run.clone(), state: RunState::Running, groups: Vec::new() };
        let (published, _) = watch::channel(first);
        Arc::new(Self {
            run,
            state: Mutex::new(State { version: 0, state: RunState::Running, groups: Vec::new() }),
            published,
            cancel: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Ask the run to stop (cancel a run CR-1): no branch starts its next
    /// call, unless it is past a non-reversible step, and the run's own code
    /// stops at its next call. Nothing in flight is interrupted.
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Whether cancelling was asked for.
    pub fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// The run's gate, every arm it schedules running inside it.
    pub fn run_gate(&self) -> Arc<crate::parallel_group::ArmGate> {
        crate::parallel_group::ArmGate::for_run(self.cancel.clone())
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

    fn group(id: &str, completed: usize, running: usize) -> GroupProgress {
        GroupProgress { id: id.into(), parent: None, label: "parallel for x".into(), total: 4, running, completed, errored: 0, cancelled: 0, closed: false }
    }

    /// FP-4: a run that waits unwinds its branches; until it ends, none of
    /// them counts as errored or cancelled, and the group stays open.
    #[test]
    fn a_waiting_runs_unwound_branches_are_not_failures() {
        let unwound = GroupProgress { errored: 2, closed: true, ..group("g1", 1, 0) };
        let shown = in_flight(&[unwound]);
        assert_eq!((shown[0].completed, shown[0].errored, shown[0].closed), (1, 0, false));
        assert_eq!(in_flight(&[GroupProgress { closed: true, ..group("g1", 4, 0) }])[0].closed, true, "a group that finished stays closed");
    }

    /// FP-4: a durable run's replay starts its groups again from pending;
    /// what a page reads keeps the furthest each group reached.
    #[test]
    fn merging_forward_never_lowers_a_groups_count() {
        let stored = vec![group("g1", 3, 1), group("g2", 1, 0)];
        let replayed = vec![group("g1", 0, 2), group("g2", 2, 0), group("g3", 0, 1)];
        let merged = merge_forward(&stored, &replayed);
        assert_eq!(merged.iter().map(|g| (g.id.as_str(), g.completed)).collect::<Vec<_>>(), vec![("g1", 3), ("g2", 2), ("g3", 0)]);
        assert_eq!(merge_forward(&merged, &merged), merged, "nothing new, nothing changes");
    }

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

    #[test]
    fn a_run_state_is_read_and_written_in_one_set_of_words() {
        for (state, word) in [
            (RunState::Running, "running"),
            (RunState::Succeeded, "succeeded"),
            (RunState::Returned, "returned"),
            (RunState::Failed, "failed"),
            (RunState::Cancelled, "cancelled"),
        ] {
            assert_eq!(state.word(), word);
            assert_eq!(serde_json::to_value(state).unwrap(), serde_json::json!(word), "a snapshot says the same word");
            let ended = (state != RunState::Running).then_some(state);
            assert_eq!(RunState::ended_from_word(word), ended, "{word} reads back as written");
        }
        assert_eq!(RunState::ended_from_word("errored"), None);
    }
}
