//! How deep a native program's agent calls nest, counted as each of the
//! program's own agents begins and ends (`corvid_agent_enter` and
//! `corvid_agent_leave`), so a recursion that never reaches its base case
//! stops at the same call and with the same sentence as on the interpreter
//! (`crate::call_depth`), before it uses up the thread's stack. An arm or
//! guard the compiler lifted into an agent of its own is not counted, as
//! the interpreter, which lifts nothing, does not count it.
//!
//! The count is per thread: a built server's requests and a library's host
//! calls each count their own.

use std::cell::Cell;

use super::outage::fail_limit;

pub use crate::call_depth::{calls_nested_too_deep, NESTED_CALL_LIMIT};

thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// An agent of the program begins. The agent a run begins with (`main`, a
/// route's handler, a job's agent, a library's exported agent) is the first,
/// which the interpreter counts as no call at all, so the program stops
/// when more than [`NESTED_CALL_LIMIT`] calls nest beneath it. Inside a
/// library's host call, or in a row `show_each` draws, the failure is held
/// instead, and the agent's body tests for it before anything else, so it
/// unwinds; the agent still leaves through [`leave`], so the count stays
/// paired. The limit is never the row's own fault: the row's end stops the
/// program with it, as the interpreter fails the whole page.
pub(super) fn enter() {
    let depth = DEPTH.with(|count| {
        let depth = count.get().saturating_add(1);
        count.set(depth);
        depth
    });
    if depth > NESTED_CALL_LIMIT + 1 {
        fail_limit(format!("corvid: runtime error: {}", calls_nested_too_deep(NESTED_CALL_LIMIT)));
    }
}

/// An agent of the program ends, by any way out.
pub(super) fn leave() {
    DEPTH.with(|count| count.set(count.get().saturating_sub(1)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_nest_up_to_the_limit_and_leave_one_by_one() {
        // The run's first agent, then the most calls the limit allows.
        for _ in 0..=NESTED_CALL_LIMIT {
            enter();
        }
        assert_eq!(DEPTH.with(Cell::get), NESTED_CALL_LIMIT + 1);
        for _ in 0..=NESTED_CALL_LIMIT {
            leave();
        }
        assert_eq!(DEPTH.with(Cell::get), 0);
        leave();
        assert_eq!(DEPTH.with(Cell::get), 0, "a leave never goes below nothing");
    }
}
