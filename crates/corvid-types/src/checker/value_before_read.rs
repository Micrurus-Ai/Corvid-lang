//! A name has a value before it is read.
//!
//! A name lives for the whole body, so `if flag: x = 1` followed by
//! `return x` names one `x`, and with `flag` false it holds nothing when
//! it is read. The rule: a read of a name the body binds is accepted only
//! where every path that reaches the read gave the name a value.
//!
//! The checker reads a body once, top to bottom, and this file keeps what
//! the rule needs as it goes: the names that hold a value on every path to
//! the line being checked, and whether that line can be reached at all. A
//! statement that binds a name adds it. Where paths part (the two sides of
//! an `if`, the arms of a `match`, a loop body that may run zero times, a
//! `try` whose `else` may run instead, the right side of `and` and `or`)
//! each path is checked from the state where they parted, and where they
//! meet the names that hold a value on every path that can reach the
//! meeting point go on. A `return`, `break` or `continue` ends its path,
//! so a branch that leaves never takes a name away. A loop body is checked
//! once, from the state before the loop: that is its first pass, and the
//! one with the fewest names bound.
//!
//! Only the names a body binds itself are held to this: a parameter, a
//! route's own values and a name bound some other way hold a value from
//! the start. A later arm of a `match` reading a name only an earlier
//! arm's pattern binds is the matrix rule's (E0274), not this one, so it
//! is not reported twice.
//!
//! See `docs/proposals/a-name-has-a-value-before-it-is-read.md`.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::Span;
use corvid_resolve::LocalId;
use std::collections::{HashMap, HashSet};

/// What one path between two lines leaves a name without: what the error
/// says about the path on which the name has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gap {
    /// The `if` with no `else`, when its condition is false.
    IfFalse,
    /// The `else` of an `if` that gives the name a value.
    Else,
    /// The `if` branch, where its `else` gives the name a value.
    Then,
    /// A loop body that may run zero times.
    LoopMayNotRun(&'static str),
    /// A `break` that leaves a `while true` loop.
    Break,
    /// An arm of a `match`.
    Arm,
    /// A side of `a if c else b`.
    ConditionalSide,
    /// The `else` of a `try`.
    TryElse,
    /// The body of a `try`, where its `else` gives the name a value.
    TryBody,
    /// The right side of `and` or `or`.
    RightSide(&'static str),
    /// A part that runs later or not at all: a lambda's body.
    MayNotRun(&'static str),
}

impl Gap {
    /// The path, as the error says it: "the `if` above gives it one only
    /// when its condition is true".
    fn path(self) -> String {
        match self {
            Gap::IfFalse => "the `if` above gives it one only when its condition is true".into(),
            Gap::Else => "the `if` above gives it one, but its `else` does not".into(),
            Gap::Then => "the `else` above gives it one, but the `if` branch before it does not".into(),
            Gap::LoopMayNotRun(kind) => format!("only the {kind} above gives it one, and a loop may run zero times"),
            Gap::Break => "a `break` leaves the `while true` loop above before it is given one".into(),
            Gap::Arm => "an arm of the `match` above does not give it one".into(),
            Gap::ConditionalSide => "one side of the `if ... else` above does not give it one".into(),
            Gap::TryElse => "the `try` above gives it one, but its `else` does not".into(),
            Gap::TryBody => "the `else` of the `try` above gives it one, but the `try` may not fail".into(),
            Gap::RightSide(op) => format!("only the right side of the `{op}` above gives it one, and that side may not run"),
            Gap::MayNotRun(what) => format!("only {what} above gives it one, and that may not run"),
        }
    }

    /// What to bind the name before, as the help says it.
    fn construct(self) -> String {
        match self {
            Gap::IfFalse | Gap::Else | Gap::Then => "the `if`".into(),
            Gap::LoopMayNotRun(kind) => format!("the {kind}"),
            Gap::Break => "the loop".into(),
            Gap::Arm => "the `match`".into(),
            Gap::ConditionalSide => "the `if ... else`".into(),
            Gap::TryElse | Gap::TryBody => "the `try`".into(),
            Gap::RightSide(op) => format!("the `{op}`"),
            Gap::MayNotRun(what) => what.into(),
        }
    }
}

/// The state at one line: the names with a value on every path to it, and
/// whether any path reaches it.
#[derive(Debug, Clone, Default)]
pub(super) struct FlowState {
    valued: HashSet<LocalId>,
    /// No path reaches this line: a `return`, `break` or `continue` came
    /// before it. A read here is never refused, and where paths meet this
    /// one adds nothing.
    ended: bool,
}

/// One `match` being checked.
#[derive(Debug, Default)]
struct OpenMatch {
    /// The state after the scrutinee, where every arm starts.
    start: FlowState,
    /// The state at the end of each arm checked so far.
    ends: Vec<FlowState>,
    /// The names the patterns of the arms checked so far bound, which a
    /// later arm's read leaves to the matrix rule (E0274).
    earlier_patterns: HashSet<LocalId>,
    /// The names this arm's pattern bound, once it is checked.
    this_pattern: HashSet<LocalId>,
    /// The names that held a value when this arm's pattern began.
    before_pattern: HashSet<LocalId>,
    /// The names an earlier arm's pattern bound, while this arm is checked.
    excused: HashSet<LocalId>,
    from_if_else: bool,
}

/// What the rule needs while a body is checked.
#[derive(Debug, Default)]
pub(super) struct ValueFlow {
    /// The names a body binds that held no value before its first binding:
    /// the names this rule holds to having a value before a read.
    tracked: HashSet<LocalId>,
    /// The state at the line being checked.
    now: FlowState,
    /// Why each name that lost its value where paths met has none.
    gaps: HashMap<LocalId, Gap>,
    /// For each loop being checked, innermost last: the state at each
    /// `break` out of it.
    breaks: Vec<Vec<FlowState>>,
    /// Each `match` being checked, innermost last.
    matches: Vec<OpenMatch>,
}

/// What a body's check saves of the body around it, to put back after.
pub(super) struct SavedFlow(FlowState, HashMap<LocalId, Gap>, Vec<Vec<FlowState>>, Vec<OpenMatch>);

impl Checker<'_> {
    /// A body starts: nothing it binds has a value yet.
    pub(super) fn flow_enter_body(&mut self) -> SavedFlow {
        SavedFlow(
            std::mem::take(&mut self.value_flow.now),
            std::mem::take(&mut self.value_flow.gaps),
            std::mem::take(&mut self.value_flow.breaks),
            std::mem::take(&mut self.value_flow.matches),
        )
    }

    /// The body ends: the body around it, if any, goes on where it was.
    pub(super) fn flow_leave_body(&mut self, saved: SavedFlow) {
        let SavedFlow(now, gaps, breaks, matches) = saved;
        self.value_flow.now = now;
        self.value_flow.gaps = gaps;
        self.value_flow.breaks = breaks;
        self.value_flow.matches = matches;
    }

    /// `local` is given a value here. Call before its type is recorded:
    /// a name with no type yet is bound for the first time, so it is one
    /// the body binds itself.
    pub(super) fn flow_give_value(&mut self, local: LocalId) {
        if !self.local_types.contains_key(&local) {
            self.value_flow.tracked.insert(local);
        }
        self.value_flow.now.valued.insert(local);
        self.value_flow.gaps.remove(&local);
    }

    /// A `return`, `break` or `continue`: nothing after it on this path runs.
    pub(super) fn flow_end_path(&mut self) {
        self.value_flow.now.ended = true;
    }

    /// A `break`: the state here is one the loop may end with.
    pub(super) fn flow_break(&mut self) {
        let now = self.value_flow.now.clone();
        if let Some(breaks) = self.value_flow.breaks.last_mut() {
            breaks.push(now);
        }
        self.flow_end_path();
    }

    pub(super) fn flow_snapshot(&self) -> FlowState {
        self.value_flow.now.clone()
    }

    pub(super) fn flow_restore(&mut self, state: FlowState) {
        self.value_flow.now = state;
    }

    /// Go back to `state`, keeping the names given a value since: a
    /// statement checked out of order, as a lambda that waits for its
    /// calls is, still binds its name.
    pub(super) fn flow_restore_adding(&mut self, mut state: FlowState) {
        state.valued.extend(self.value_flow.now.valued.iter().copied());
        self.value_flow.now = state;
    }

    /// Paths meet: each path's state, with what it lacks a name for. A
    /// name goes on with a value only when every path that reaches here
    /// gave it one.
    pub(super) fn flow_join(&mut self, paths: Vec<(FlowState, Gap)>) {
        let live: Vec<&(FlowState, Gap)> = paths.iter().filter(|(state, _)| !state.ended).collect();
        let Some(((first, _), rest)) = live.split_first() else {
            self.value_flow.now = FlowState { valued: HashSet::new(), ended: true };
            return;
        };
        let mut valued = first.valued.clone();
        for (state, _) in rest {
            valued.retain(|local| state.valued.contains(local));
        }
        for (state, _) in &live {
            for local in &state.valued {
                if valued.contains(local) {
                    continue;
                }
                if let Some((_, gap)) = live.iter().find(|(other, _)| !other.valued.contains(local)) {
                    self.value_flow.gaps.insert(*local, *gap);
                }
            }
        }
        self.value_flow.now = FlowState { valued, ended: false };
    }

    /// Check a part that may run later or not at all; after it, the names
    /// it gave a value to have none.
    pub(super) fn flow_may_not_run<T>(&mut self, gap: Gap, check: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.flow_snapshot();
        let result = check(self);
        let after = self.flow_snapshot();
        self.flow_join(vec![(after, gap), (before, gap)]);
        result
    }

    /// A loop starts; its body is checked from the state before it.
    pub(super) fn flow_enter_loop(&mut self) -> FlowState {
        self.value_flow.breaks.push(Vec::new());
        self.flow_snapshot()
    }

    /// The loop ends. A loop that may run zero times ends with what held a
    /// value before it; a `while true` loop ends only at a `break`, with
    /// what held a value at every `break`.
    pub(super) fn flow_leave_loop(&mut self, entry: FlowState, kind: &'static str, forever: bool) {
        let breaks = self.value_flow.breaks.pop().unwrap_or_default();
        if forever {
            self.flow_join(breaks.into_iter().map(|state| (state, Gap::Break)).collect());
            return;
        }
        let body_end = self.flow_snapshot();
        let gap = Gap::LoopMayNotRun(kind);
        let mut paths = vec![(entry, gap), (body_end, gap)];
        paths.extend(breaks.into_iter().map(|state| (state, gap)));
        self.flow_join(paths);
    }

    /// A `match` starts, after its scrutinee.
    pub(super) fn flow_enter_match(&mut self, from_if_else: bool) {
        let start = self.flow_snapshot();
        self.value_flow.matches.push(OpenMatch { start, from_if_else, ..OpenMatch::default() });
    }

    /// An arm starts, from the state where every arm starts.
    pub(super) fn flow_enter_arm(&mut self) {
        let Some(frame) = self.value_flow.matches.last_mut() else { return };
        frame.excused = frame.earlier_patterns.clone();
        frame.before_pattern = frame.start.valued.clone();
        let start = frame.start.clone();
        self.flow_restore(start);
    }

    /// The arm's pattern is checked: the names it bound are noted.
    pub(super) fn flow_after_pattern(&mut self) {
        let now = self.value_flow.now.valued.clone();
        let Some(frame) = self.value_flow.matches.last_mut() else { return };
        frame.this_pattern = now.difference(&frame.before_pattern).copied().collect();
    }

    /// The arm ends.
    pub(super) fn flow_leave_arm(&mut self) {
        let now = self.flow_snapshot();
        let Some(frame) = self.value_flow.matches.last_mut() else { return };
        frame.ends.push(now);
        let this_pattern = std::mem::take(&mut frame.this_pattern);
        frame.earlier_patterns.extend(this_pattern);
        frame.excused.clear();
    }

    /// The `match` ends: a name goes on with a value when every arm gave
    /// it one.
    pub(super) fn flow_leave_match(&mut self) {
        let Some(frame) = self.value_flow.matches.pop() else { return };
        let gap = if frame.from_if_else { Gap::ConditionalSide } else { Gap::Arm };
        if frame.ends.is_empty() {
            self.flow_restore(frame.start);
            return;
        }
        self.flow_join(frame.ends.into_iter().map(|state| (state, gap)).collect());
    }

    /// A read of `local`, written `name` at `span`: refused when some path
    /// to it gave the name no value. Returns whether it was refused.
    pub(super) fn flow_refuses_read(&mut self, local: LocalId, name: &str, span: Span) -> bool {
        let flow = &self.value_flow;
        if !flow.tracked.contains(&local) || flow.now.ended || flow.now.valued.contains(&local) {
            return false;
        }
        if flow.matches.iter().any(|frame| frame.excused.contains(&local)) {
            return false;
        }
        let (path, before) = match flow.gaps.get(&local) {
            Some(gap) => (gap.path(), gap.construct()),
            None => ("it is given one only below this line".to_string(), "this line".to_string()),
        };
        let kind = TypeErrorKind::LocalMayHaveNoValue { name: name.to_string(), path, before };
        self.errors.push(TypeError::new(kind, span));
        // Said once: the reads after this one on the same path are the
        // same fault, and the code after it is checked as written.
        self.value_flow.now.valued.insert(local);
        true
    }
}
