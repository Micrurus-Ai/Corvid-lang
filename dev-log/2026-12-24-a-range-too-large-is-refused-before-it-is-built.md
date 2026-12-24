# A range too large to hold is refused before it is built

Slice 1 of `docs/proposals/a-range-too-large-is-refused-before-it-is-built.md`. Backend and AI roadmap: "A range too large to hold stops a program with no sentence".

## What changed

- `corvid_runtime::list_size` holds the one rule for how many items a list can hold: a 24-byte header plus 8 bytes an item, within an `i64`. That is the check the C runtime's `corvid_list_new` already makes before it aborts, so the two cannot disagree, and the rule does not depend on the machine. `range_length(start, end)` counts without overflow and refuses with one sentence:
  `` `range(0, 9223372036854775807)` asks for 9223372036854775807 numbers, more than a list can hold (at most 1152921504606846972) ``
- **The interpreter**'s `RangeIntList` arm (`corvid-vm/src/interp/expr.rs`) asks it first and raises the sentence as an arithmetic error at the call. Before, it panicked while it allocated. The file is the interpreter session's; Desktop agreed that this pull request edit it, so both halves land together.
- **A built program** calls a new export, `corvid_range_length(start, end, line)`, before `corvid_list_range`. It stops through `stop_program` with the sentence and the line, as a number method does. Before, it aborted in `corvid_list_new` with nothing said and, on a built server, without ending the run's record.

## Filed

- A range a list can hold but memory cannot supply still stops without naming the range (slice 2).
- A `for` loop over a range still builds the whole list first (slice 3).

Both are on the backend and AI roadmap.

## Tested

- `native_run_time_errors::a_range_too_large_to_hold_is_refused_alike_on_both_engines` runs the same program on the interpreter and as a built binary. A small range answers the same on both. `range(0, i64::MAX)` stops both with the same sentence, and the built program adds `at line 3`. With the two engines' calls taken out, it failed: the built program aborted with nothing said.
- `list_size`'s own tests cover the empty range, the largest range allowed, one past it, and a range wider than an `Int`.
- These pass: `native_run_time_errors` (2), `builtin_methods_e2e`, `while_loop_e2e`, `agent_graph`, `tables_atomic`, `native_routes` and `stacked_driver`. The library tests of `corvid-vm` (340) and `corvid-codegen-cl` (75) pass, and `cargo check --workspace --all-targets` is clean.

## Not tested

- A range that fits the rule but not the machine's memory. That is slice 2.
