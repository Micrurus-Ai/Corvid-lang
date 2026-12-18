# `atomic:` blocks in a built program

2026-12-17. The native half of issue #735, which Desktop handed to Mac. Folded into the pull request for named records (#895), which had not yet entered the merge queue.

## What changed

- **Runtime** (`ffi_bridge/atomic_exports.rs`, new). `corvid_atomic_begin(database)`, `corvid_atomic_commit()` and `corvid_atomic_rollback()` call the runtime's own `table_begin`, `table_commit` and `table_rollback`, so the database and the trace see what the interpreter's `eval_atomic` gives them.
- **Table calls** (`table_exports.rs`, Desktop's file, changed at Desktop's request). `get` and the four writes run in the open transaction: `table.target(transaction)`, where they passed `None` before.
- **Where the open transaction lives.** It is held per thread. The proposal planned the arm slots; its section 5 now records why per-thread holding gives every case the same answer.
- **Code generator** (`lowering/stmt.rs::lower_atomic`). It begins the block, lowers the body, then commits. While the body is lowered, `emit_function_return` rolls back first, so a `?` that leaves the block undoes it.
- **Second line.** `corvid_runtime_shutdown` rolls back a block the run left open, and names its database on stderr as an internal compiler error.
- **Ownership analysis** (`dataflow/cfg.rs`, `dup_drop.rs`). An `atomic:` body has its own block and nav step (`IrNavStep::AtomicBody`). Before, it was one opaque statement, on the note that native code never met one.

## Found and fixed on the way

- **`?` on a write was refused natively** inside a function answering `Result<Row, Conflict<Row>>`. The write's conflict names only its own cases, and the native scan compared the cases. Native code holds every `Conflict<Row>` as one sum type, so the scan now compares layouts (`same_native_layout`).
- **A `match` arm could not hold `UnwrapGrounded`**, the conversion that hands a grounded value where a plain one is wanted. The starter board's `plan_goal` needs it. It takes the value and gives back what it holds, so it is safe in an arm.

## Tested

- `crates/corvid-driver/tests/native_atomic_blocks.rs`, on SQLite, compares both tiers:
  - `an_atomic_block_commits_or_rolls_back_alike_on_both`: the board's `add_planned` as written, and a block a `?` leaves after its first write. It compares the answers, the allocation count, and every `table:` call in both traces, begin, commit and rollback included.
  - `a_failure_inside_a_block_keeps_nothing_on_both`: a division by zero after a write stops both tiers, and the database keeps no row.
- `table_exports.rs::a_block_left_open_when_the_run_ends_keeps_nothing`: a write in an open block is undone when the block is taken as left open.
- `native_ability.rs` unit tests: `a_write_propagates_its_conflict_into_any_conflict_of_its_row` and `a_match_arm_hands_on_a_grounded_value`. The second fails without the new arm.
- Passing: `cargo test` for the `corvid-codegen-cl` and `corvid-driver` libraries, `native_table_writes`, `native_table_reads`, `tables_atomic`, `named_records`, `cargo check --workspace --all-targets`, and the corpus gate (only the deliberate fixture fails).

## Not tested

- Postgres. The native tests run on SQLite only, as the other native table tests do.
- The second line through the real entry points. The bridge is process-wide, and its tests are ignored by default, so the test drives the same take-and-rollback without it.
- `UnwrapGrounded` in an arm on both tiers. A grounded value comes from a model, so only the scan's acceptance is tested.
- The starter board end to end. It is next refused at `button_for`, then at tables in a built server.
