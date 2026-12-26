# A name has a value before it is read

Found on 2026-12-26 while building #1394; not yet on the readiness list. It went ahead of the list's order because it stops a run on some inputs and gave a wrong answer from a build.

## The bug

Nothing checked that a local has a value before it is read. `if flag: x = 7` then `return x` passed `corvid check`. Measured with a binary built from `origin/main` (167edcd94) on 2026-12-26, one run each:

OLD_BEHAVIOUR

## What changed

- `crates/corvid-types/src/checker/value_before_read.rs` (new): the names that hold a value on every path to the line being checked, and whether the line is reached at all. Paths part and meet at the points the checker's walk already has: `stmt.rs` (`if`, `else`, `for`, `while`, `while true`, `return`, `break`, `continue`, a `parallel:` arm, a lambda that waits for its calls), `match_check.rs` (each arm starts from the state after the scrutinee; after the `match`, what every arm bound), `ops.rs` (the right side of `and`/`or`, `try ... else`), `expr.rs` (a lambda's body, a `parallel for` body, a `replay`).
- `branch_bindings.rs`: `bind_local` marks the name as having a value, and `read_local` refuses a read some path left empty with the new `E0275` (`TypeErrorKind::LocalMayHaveNoValue`), naming the variable, pointing at the read and saying which path left it empty. One error per name per path: the reads after it are the same fault.
- `struct_literal_check.rs`: a shorthand field (`Point { x }`) reads through `read_local`, so it is held to every rule a read is (this rule, and `E0272`/`E0273`, which it skipped before).
- `stmt.rs`: `check_block_then`, so a test's or eval's assertions are checked as the body's last lines and see the names it bound.
- `tests/branch_bindings.rs`: one accepted program read a name after a `for` loop that may run zero times; it is now a `while true` loop, keeping what the test holds (this file is also edited by #1394).
- Error reference regenerated; grammar comment, proposal, release note, learnings entry.

## Decisions

- **In the checker's one walk, not a second pass.** The checker already decides where paths part; a separate pass over the tree would be a second copy of those decisions.
- **Only names the body binds itself are tracked.** A name is tracked when a statement or pattern gives it its first type; parameters, route values, lambda parameters and `try ... else failure` names hold a value from the start and are never refused.
- **A later arm reading an earlier arm's pattern name is left to `E0274` (#1394)**, which answers it precisely with the pattern matrix; this rule does not report it a second time.
- **`while true` is the one loop known to run.** Any other condition, even a constant one, may be false the first time.

## Tested

TESTED

## Not tested

NOT_TESTED

## Found

FOUND
