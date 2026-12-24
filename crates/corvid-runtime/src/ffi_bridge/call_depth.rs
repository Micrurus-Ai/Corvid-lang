//! How deep a native program's agent calls nest, counted at each call, so
//! a recursion that never reaches its base case stops at the same call and
//! with the same sentence as on the interpreter, before it uses up the
//! thread's stack.
//!
//! The count is per thread: a built server's requests and a library's
//! host calls each count their own calls.

use std::cell::Cell;

use super::outage::{fail_stop, LibraryStop};

/// The deepest a program's agent calls may nest, on both engines. Counted,
/// like a calc's step budget, so the same program stops at the same call on
/// every machine, whatever the size of the stack that runs it.
pub const NESTED_CALL_LIMIT: u32 = 10_000;

/// What a program whose calls nested past `limit` is told, on both engines.
pub fn calls_nested_too_deep(limit: u32) -> String {
    format!("calls nested more than {limit} deep, so the run stopped; a recursion that never reaches its base case does this")
}

thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// An agent call begins: one deeper. Past [`NESTED_CALL_LIMIT`] the
/// program stops, saying so; inside a library's host call the failure is
/// held instead, this answers 0, and the caller skips the call and unwinds
/// to the host. Otherwise it answers 1, and the call goes ahead.
#[no_mangle]
pub extern "C" fn corvid_call_enter() -> i64 {
    let depth = DEPTH.with(Cell::get) + 1;
    if depth > NESTED_CALL_LIMIT {
        fail_stop(format!("corvid: runtime error: {}", calls_nested_too_deep(NESTED_CALL_LIMIT)), LibraryStop::Error);
        return 0;
    }
    DEPTH.with(|count| count.set(depth));
    1
}

/// An agent call that [`corvid_call_enter`] let go ahead returned.
#[no_mangle]
pub extern "C" fn corvid_call_leave() {
    DEPTH.with(|count| count.set(count.get().saturating_sub(1)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_nest_up_to_the_limit_and_leave_one_by_one() {
        for _ in 0..NESTED_CALL_LIMIT {
            assert_eq!(corvid_call_enter(), 1);
        }
        assert_eq!(DEPTH.with(Cell::get), NESTED_CALL_LIMIT);
        for _ in 0..NESTED_CALL_LIMIT {
            corvid_call_leave();
        }
        assert_eq!(DEPTH.with(Cell::get), 0);
        corvid_call_leave();
        assert_eq!(DEPTH.with(Cell::get), 0, "a leave never goes below nothing");
    }
}
