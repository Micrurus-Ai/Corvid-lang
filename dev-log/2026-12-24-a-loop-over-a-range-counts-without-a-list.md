# A loop over a range counts without a list

Slice 3 of `docs/proposals/a-range-too-large-is-refused-before-it-is-built.md`. Backend and AI roadmap: "A `for` loop over a range builds the whole list first".

## What changed

- `corvid_ir::counted_range(iter)` is the one rule for which loops count. It matches a `for` whose iterable is the `range(start, end)` call itself, typed as a plain `List<Int>`, and returns `start` and `end`. A range kept in a variable, or a grounded or untrusted one, is not matched and is built as a list, as before.
- **The interpreter** (`corvid-vm/src/interp/stmt.rs`, Desktop's file, edited with notice under the agreed proposal) checks the rule before it evaluates the iterable. It evaluates `start` and then `end`, as the call does, and binds `Value::Int(n)` for each pass, with the same round count and the same `break`, `continue` and `return` as a list loop.
- **Native code** (`lower_counted_for`) does the same with two variables: the loop's variable and a separate count. The body may assign to `n` and the next pass still takes the next number. The count never passes `end`, so the step cannot overflow. No list is made, so there is nothing to release.

## The stack a run needs

The first version put the counted loop inside the `For` arm of `eval_stmt`. That made the state of every statement's future larger. `tables_query::a_recorded_run_replays_its_queries_without_the_database` nests deeply enough that it then overflowed the 2 MB test stack on Linux in CI's PostgreSQL job. Before, it overflowed only on macOS (readiness item 314). I measured with `RUST_MIN_STACK` on macOS: `main` passes at 2112 KB, and the first version overflowed there. The loop is now a boxed method of its own, `eval_counted_for`, and the test passes at 2112 KB and overflows at 2048 KB, exactly as on `main`. Item 314, the depth itself, stays open.

## Made stronger on the way

The interpreter had three identical nested copies of `want_int` in `interp/expr.rs`. The loop needed a fourth, so there is now one, `require_int`, beside `require_bool`, and the three copies call it.

## Tests changed

The slice 1 and slice 2 tests looped over `range(0, end)` directly. With this slice, such a loop counts instead of building a list, so it would run for ever and never reach the refusal. Their program now keeps the range as a value (`numbers = range(0, end)`), which is still built and refused, and the line it names is still line 3.

## Tested

- `native_run_time_errors::a_loop_over_a_range_counts_without_a_list_on_both_engines` runs three cases on the interpreter and as a built binary:
  - a loop over `range(0, 9223372036854775807)` stopped by `break` after three passes;
  - `range(big - 2, big)`, which ends at the largest `Int`;
  - a body that sets `n`.
  
  Each gives the same answer on both engines. With both engines' changes taken out, it failed: the first loop was refused as more than a list can hold.
- `a_counted_loop_stops_at_its_budget` runs an agent with `@budget($0.50)` whose loop over `range(0, 10^18)` calls a priced mock model, with `corvid run --target interpreter` and `--target native`. Both stop at the second call with `budget exceeded: used $0.6000 over budget $0.5000`. A range that now runs, where it used to be refused, still stops where a budget says.
- The rest of `native_run_time_errors` passes. The library tests of `corvid-vm` (340), `corvid-codegen-cl` (77) and `corvid-ir` (50) pass. The `corvid-codegen-cl` parity suite passes (448). `cargo check --workspace --all-targets` is clean.

## Not tested

- `continue` inside a counted loop has no case of its own; the counted loop takes it on the same path as a normal pass.
- A loop over a grounded or untrusted range is still built as a list. That is unchanged, and no new test covers it.
