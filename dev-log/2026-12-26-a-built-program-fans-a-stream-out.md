# A built program fans a stream out

Readiness item 344, the native half of stream fan-out. `split_by`, `merge` and `ordered_by` ran on the interpreter, and a built program refused all three by name. A program that groups a model's stream by a field, or merges several streams into one, could not be shipped as a binary. The interpreter's grouping by `==` and sorting by value reached `main` in #1385, which unblocked this. [Proposal](../docs/proposals/a-built-program-fans-a-stream-out.md).

## What changed

- **One runtime call per operation** (`corvid-runtime/src/ffi_bridge/stream_fan_out.rs`):
  - `corvid_stream_split_by` gives a list of streams;
  - `corvid_stream_merge` gives one stream, for `merge` and for `merge(...).ordered_by(...)`;
  - `corvid_stream_sorted` gives one stream, for `ordered_by("sorted")` on a stream that is not a merge.

  Each reads its sources with the `next` a `for` loop uses (`stream_next_checked`, split out of `corvid_stream_next`), so deadlines, budgets and held failures apply as in a loop. Each hands back the list-backed stream native code already had for a typed stream answered whole.
- **No second copy of a rule.**
  - Groups are told apart by `corvid_structural_eq`, with the equality layout code generation emits for the key's type. So `0.0` and `-0.0` are one group, and each `NaN` is a group of its own, as a map key is on the interpreter.
  - A sorted stream uses `list.sort()`'s comparator, lifted into `list_sort::sort_slots`, which both call.
  - The order codes are one table, `corvid_runtime::merge_order::MergeOrder`.
- **Code generation** (`lowering/expr/stream_fan_out.rs`):
  - it passes the key's offset and layout, the order, and the typeinfos of the lists the runtime builds;
  - `ordered_by("fifo")` and `ordered_by("fair_round_robin")` on a single stream compile to the stream itself, as on the interpreter;
  - the list type of each stream's items, which a program never writes, gets its typeinfo emitted.
- **A source that fails partway** fails the call. The items read so far and the sources are let go, and the call answers null with the failure held. The outage plan counts the three as able to fail, and the expansion pass hoists and tests each, so a `try` around one catches the failure.

## Found and fixed on the way

- **The two ownership passes disagreed.** The dataflow pass read a fan-out's stream as borrowed (`dataflow/cfg.rs`), while `ownership.rs` read it as taken. Nothing had compiled a fan-out before, so they never met. A stream held in a name was let go twice, and the program stopped on a freed value. Both now read it as taken.
- **The expansion pass tested nothing after a fan-out.** Counting the operations in `op_can_fail` did nothing until `dup_drop/propagation.rs` hoisted them. `hoisted_children` now also names a fan-out's operand, so a failing call there unwinds exactly.

## Filed

- **356, fixed here too:** native code refused `yield echo(x)` under a `try`. The expansion pass already took a failing call out of a `yield` and tested after it, but the outage plan still said nothing in a `yield` is hoisted from. It now reads a `yield` as it reads a `return`. `outages::a_yielded_call_that_fails_is_caught_by_a_try_around_its_reader` runs it on both engines; without the fix it is refused.
- **358:** `split_by` compares each key with one key per group, where the interpreter hashes the key.

## Tested

- `corvid-codegen-cl --test parity stream_fan_out` (9). Each program runs on the interpreter and as a built binary, with every allocation counted. The cases:
  - groups in arrival order;
  - a `Float` key grouping `0.0` with `-0.0`;
  - `fifo`, `fair_round_robin` and a `fifo` merge;
  - a single stream ordered without sorting;
  - sorted numbers, alone and merged;
  - sorted text and decimals;
  - a merge of a stream with no items;
  - a stream held in a name. This one failed before the dataflow fix, with "the cycle collector found a reference ... which is not a live value".
- `corvid-codegen-cl --test parity outages::a_stream_fan_out_whose_source_fails_partway_is_caught_by_a_try` (1). A `try` catches the failure from `split_by`, a sorted stream, a fair merge of groups and a fair merge of two streams, on both engines. Before the ownership fix it failed with "corvid_release on already-freed allocation". Before the expansion fix it was refused.
- `corvid-codegen-cl --test parity` (481, all), `--lib` (78), `--test outage_expansion` (4); `corvid-runtime --lib` (1088, including the order table's round trip) and `--test cdylib_catalog` (34); `cargo check --workspace --all-targets`.

## Not tested

- A prompt's stream as the source. Fan-out reads it through the same `next` a loop does, which the prompt-stream tests hold, but no test fans one out.
- A built server route that fans a stream out.
- A merge of streams that fail at different points under `fair_round_robin`. The case with two failing streams fails at the first, as the interpreter does, but the test does not check which item it failed at.
