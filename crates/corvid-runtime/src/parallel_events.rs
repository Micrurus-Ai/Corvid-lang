//! The host events a run records for arms that run at once: a
//! `parallel:` block's named calls and a fan-out's items. The VM writes
//! them; replay reads `scheduled` and `outcomes` to reproduce a
//! cancellation, and lineage reads all four to draw the group and a
//! branch per arm. One spelling here, so writer and readers cannot drift.
//!
//! In trace order, one group reads:
//!
//! - `parallel.scheduled`: the group starts. Its `form` is `block` or
//!   `fan_out`, its `label` is what lineage names it (`parallel`,
//!   `parallel for doc`), and it carries `limit` and each arm's worst-case
//!   cost and reversibility.
//! - for each arm that started, in arm order: `parallel.branch.started`,
//!   the steps that arm took, then `parallel.branch.finished` with its
//!   `outcome` (`completed`, `errored` or `cancelled`) and `cost`, what it
//!   actually spent. Each arm writes into a buffer of its own, flushed in
//!   arm order at the join, so its steps sit between its two records with
//!   the times they happened.
//! - `parallel.outcomes`: the group ends, with every arm's outcome and cost,
//!   including arms that never started because a failure came first.
//!
//! Replay skips host events, so none of these changes what a replay does.

/// A group of arms starts.
pub const PARALLEL_SCHEDULED: &str = "parallel.scheduled";

/// One arm starts, written into that arm's own trace buffer.
pub const PARALLEL_BRANCH_STARTED: &str = "parallel.branch.started";

/// One arm ends, written into that arm's own trace buffer.
pub const PARALLEL_BRANCH_FINISHED: &str = "parallel.branch.finished";

/// A group of arms ends.
pub const PARALLEL_OUTCOMES: &str = "parallel.outcomes";
