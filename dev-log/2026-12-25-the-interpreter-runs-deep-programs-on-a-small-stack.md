# The interpreter runs deep programs on a small stack

Readiness item 314, found on macOS: `cargo test -p corvid-driver --test tables_query` overflowed a 2 MB thread stack in a debug build. A program that nested a few calls deep crashed the whole process.

## What was wrong

Measured on Linux, debug build, by reading the stack pointer at each level of a recursive agent (`return 1 + depth(n - 1)`):

| | Stack per call level | Levels on a 2 MB thread |
| --- | --- | --- |
| Before | about 440 KB | about 4 |
| After shrinking the frames | about 71 KB (110 KB with an `if` in a `for` per level) | about 28 |
| After the stack rule as well | the same | up to the 10,000-call limit |

Most of the 440 KB was two functions: the statement evaluator (about 176 KB) and the call dispatcher (about 150 KB). Each was one `async` match over every kind of statement or call, and polling such a future reserves stack for the locals of every arm at once. An unoptimized build gives each local its own slot.

## What changed

- **Each arm is its own boxed future.** `eval_stmt` and `dispatch_evaluated_call` now box each arm, as `eval_expr` already did. Only the arm that runs is on the stack. The three share one macro, `boxed_arms!`.
- **Each block is polled with room to spare** (`interp/stack_room.rs`). When less than 512 KB is left, the block is polled on a fresh 4 MB stack (the `stacker` crate, which was already in the build through `chumsky`). How deep a program may nest no longer depends on the thread that runs it.
- **Calls nest at most 10,000 deep, counted.** A recursion with no base case stops with "calls nested more than 10000 deep, so the run stopped; a recursion that never reaches its base case does this", at the same call on every machine. Before, it overflowed and crashed. The count is carried into mock bodies, fixtures and `parallel` arms, so a recursion through them is counted too.

## Decisions

- **Shrink, then grow, then count.** Shrinking alone reaches about 28 levels on 2 MB in a debug build, which is not ordinary depth. A larger thread in the interpreter would fix only the threads it owns. A server's worker or a test's thread is not one of them. Growing the stack makes the depth independent of the thread. Counting the calls stops a runaway recursion before it uses the machine's memory, and stops it at the same call everywhere, as the compiler's calc evaluation already does with `BUDGETED_CALL_DEPTH`.
- **The limit is 10,000.** A runaway recursion reaches it in 1.8 seconds using 660 MB in a debug build (one run, Linux). An optimized build's frames are smaller.
- **A typed error, not `Other`.** `InterpErrorKind::CallsNestTooDeep { limit }` is not an outage, so `try` does not catch it, like a spent step budget.

## Found and filed

- Native code has no such limit. A built program that recurses without end overflows its stack, as it did before. Filed for the readiness list in the pull request.

## Tested

- `tests::deep_programs` in `corvid-vm`: three programs, each run in a child process on a 2 MB thread in a debug build. A recursive agent 200 calls deep, calls nested in a `for` and an `if` 200 deep, and a recursion with no base case. All three crashed the child with a stack overflow before the change, on Linux. After it, the first two give 200 and the third stops with the sentence.
- Speed, a loop of 200,000 passes with an agent call on every third: see the pull request.

## Not tested

- macOS and Windows, until this change's CI run.
- Native code. The change is in the interpreter only.
