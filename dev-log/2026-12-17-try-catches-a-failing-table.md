# A `try` catches a failing database in a built program

**Date:** 2026-12-17. Part of #735 (tables in native code); builds on #809.

## What was built

A table operation's database can fail with an outage (`DatabaseFailed`), which the interpreter's `try` catches. Native code refused any `try` that reached a table operation, because the expansion pass did not hoist one: the read stopped the program instead.

- `OutagePlan::op_can_fail` is the one answer to "can this node raise an outage": a call that can, a list method whose callback can, a fan-out, or a table operation. `can_fail` and `block_can_fail` both ask it, so the plan, the arm lifting (`outage_lift`, through `can_fail_or_trap`) and the tier picker agree.
- The expansion pass (`dup_drop/propagation.rs`) hoists a table operation and tests the slot after it, as it does a failing call, and expands its arguments first.
- `lower_table_op` reads `outage_checked` and stops on a pending outage only when no test follows, as every failing call does. The runtime already held a database failure while the program catches natively, writing `0` for the answer (`table_exports.rs`, unchanged).
- A table operation that is not hoisted (an `atomic` block, or a lambda in a program with no `try`) still refuses a `try` by name, naming whether it reads or writes the table. `TableOp::verb` is the one place that word comes from; `table_call.rs` uses it too.

## Tested

- `native_table_reads.rs::a_try_catches_a_failing_read_on_the_interpreter_and_built`: a database never migrated, a `try` around an agent that reads and a `try` around the read itself; the interpreter and the built binary give the same fallbacks, and the binary frees what it made. Before the change it failed: the program was refused natively ("whose failure native code cannot catch yet"). It replaces the test that held that refusal.
- `native_table_reads.rs` 6, `native_table_writes.rs` 4 (every write is now hoisted and tested), `corvid-codegen-cl --lib` 71, `corvid-types` table tests 29, the parity suite 372, native ability 57, the corpus (diverges only on the deliberate fixture). macOS, cargo 1.98, SQLite.

## Not tested

- Postgres, which CI's Postgres job runs.
- A `try` around a write whose database fails: the write path is hoisted by the same arm as `get`, but no test makes a write fail.
