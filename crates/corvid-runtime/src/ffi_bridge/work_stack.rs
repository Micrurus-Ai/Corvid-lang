//! The stack the runtime's work is done on: [`on_work_stack`].
//!
//! Native code waits for the runtime's work (a table write, a model call,
//! a tool) on the thread that called it, and that work is polled on the
//! caller's stack. A built program's main thread has whatever stack its
//! start gave it: 8 MB on Linux and macOS by default, less under a lower
//! `ulimit -s`, 1 MB on Windows before #1549. A host that calls a built
//! library gives its own threads' stacks, which can be far smaller. A
//! table write needs more than 1 MB, so the same program answered on one
//! machine and was ended by the system, writing nothing, on another.
//!
//! So the work is done on a stack of [`WORK_STACK_BYTES`], the same on
//! every system and in every kind of built program: a program, a server's
//! runners and a library's functions alike. It is not a thread of its own:
//! the work runs on the calling thread, switched to that stack, so nothing
//! the work borrows has to be sent anywhere and a call costs no thread.
//! Each thread keeps its stack once made, so only its first wait reserves
//! one.

use corosensei::stack::DefaultStack;
use std::cell::RefCell;

/// The stack the runtime's work is done on, in bytes. It is reserved as
/// virtual memory with a guard page below it, so work that needs more
/// stops the program loudly; only the pages used are ever backed. Eight
/// megabytes is the main thread's own stack on Linux and macOS, and what a
/// built program's link asks for on Windows.
pub const WORK_STACK_BYTES: usize = 8 * 1024 * 1024;

thread_local! {
    /// This thread's work stack, kept between waits. Taken out while
    /// work runs on it, so a wait inside that work gets a stack of its own.
    static KEPT: RefCell<Option<DefaultStack>> = const { RefCell::new(None) };
}

/// Runs `work` on this thread, on a stack of [`WORK_STACK_BYTES`], and
/// returns its answer. A panic in `work` comes back out of this call.
pub fn on_work_stack<R>(work: impl FnOnce() -> R) -> R {
    let kept = KEPT.with(|kept| kept.borrow_mut().take());
    let mut stack = match kept {
        Some(stack) => stack,
        None => DefaultStack::new(WORK_STACK_BYTES)
            .unwrap_or_else(|e| panic!("corvid: could not reserve a {WORK_STACK_BYTES}-byte stack for the runtime's work: {e}")),
    };
    let answer = corosensei::on_stack(&mut stack, work);
    KEPT.with(|kept| *kept.borrow_mut() = Some(stack));
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses about `kb` kilobytes of stack, and answers what it summed so
    /// the frames are not folded away.
    #[inline(never)]
    fn deep(kb: usize) -> u64 {
        let mut frame = [0u8; 1024];
        frame[kb % 1024] = 1;
        let here = std::hint::black_box(&frame).iter().map(|&b| b as u64).sum::<u64>();
        if kb == 0 {
            here
        } else {
            here + deep(kb - 1)
        }
    }

    /// A thread with 256 KB of stack does 4 MB of work through
    /// `on_work_stack`, as a library's host thread would, and does it again
    /// on the stack it kept.
    #[test]
    fn work_on_a_small_thread_has_the_stated_stack() {
        let answer = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| (on_work_stack(|| deep(4 * 1024)), on_work_stack(|| deep(4 * 1024))))
            .unwrap()
            .join()
            .expect("work on the stated stack does not run out");
        assert_eq!(answer, (4 * 1024 + 1, 4 * 1024 + 1));
    }

    /// A panic in the work comes back out, and the thread can wait again.
    #[test]
    fn a_panic_in_the_work_comes_back_out() {
        let caught = std::panic::catch_unwind(|| on_work_stack(|| panic!("the work failed")));
        assert!(caught.is_err());
        assert_eq!(on_work_stack(|| 7), 7);
    }

    /// Work that waits again inside itself gets a second stack.
    #[test]
    fn a_wait_inside_work_has_a_stack_of_its_own() {
        assert_eq!(on_work_stack(|| on_work_stack(|| deep(16)) + 1), 18);
    }
}
