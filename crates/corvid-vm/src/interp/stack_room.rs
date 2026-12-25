//! Room on the stack for a program's nesting.
//!
//! The interpreter evaluates a program by nesting its own calls: each
//! block a program enters, and each agent it calls, adds the frames that
//! poll it. How deep a program may nest therefore must not depend on the
//! stack of whatever thread runs it, which is 16 MB under `corvid run`
//! and 2 MB on a server's worker thread or in a test, nor on whether the
//! build is optimized. Two rules make it not depend on either:
//!
//! 1. Each block is polled with room to spare: when less than
//!    [`ROOM_FOR_ONE_LEVEL`] is left on the current stack, the block is
//!    polled on a fresh stack of [`MORE_STACK`] instead. The state a block
//!    keeps across an `.await` already lives on the heap, so only the
//!    frames polling it move.
//! 2. A program's calls nest at most [`NESTED_CALL_LIMIT`] deep, counted,
//!    so a recursion that never reaches its base case stops with a
//!    sentence (`InterpErrorKind::CallsNestTooDeep`) on every machine at
//!    the same call, before it uses the machine's memory.

use futures::future::BoxFuture;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

/// The deepest a program's calls may nest: the one limit both engines
/// count against (`corvid_runtime::call_depth`), so a built program stops
/// at the same call.
pub(crate) use corvid_runtime::call_depth::NESTED_CALL_LIMIT;

/// What one level of a program's nesting may need: the frames from one
/// block to the next an unoptimized build polls (about 110 KB, measured
/// for an `if` inside a `for` that calls an agent), and whatever a
/// builtin, a database query or a tool's dispatch uses below them.
const ROOM_FOR_ONE_LEVEL: usize = 512 * 1024;

/// The size of each fresh stack a deep program's blocks are polled on.
const MORE_STACK: usize = 4 * 1024 * 1024;

/// A block's evaluation, polled with [`ROOM_FOR_ONE_LEVEL`] to spare.
pub(super) struct WithStackRoom<'a, T>(pub(super) BoxFuture<'a, T>);

impl<T> Future for WithStackRoom<'_, T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let block = &mut self.0;
        stacker::maybe_grow(ROOM_FOR_ONE_LEVEL, MORE_STACK, || block.as_mut().poll(cx))
    }
}
