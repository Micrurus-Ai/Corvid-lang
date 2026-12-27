# A sorted stream sorts by value, as a list does

Market-readiness item 523, found by #1378 (item 495).

## What was wrong

`ordered_by("sorted")`, on one stream or on `merge(...)`, sorted the elements on the interpreter by their JSON text (`sort_chunks` in `corvid-vm/src/interp/stream_ops.rs`). As text, `10` comes before `9`, `10.0` before `2.5`, and a record `{"n":10}` before `{"n":9}`. A sorted stream came out in the wrong order with no error.

## What changed

- `sort_chunks` sorts with `sort_order` (`interp/expr.rs`), the comparison `list.sort()` uses. It was the closure inside `ListSort`; it is now a named function both call, built on `corvid_runtime::list_order`, the order native code sorts a list by. `Int` by value, `Float` by its total order (`-0.0` before `0.0`), text by its bytes. The sort is stable, as a list's is, so equal elements keep the order they arrived in (for `merge`, stream by stream).
- The checker refuses `ordered_by("sorted")` on a stream whose element type has no order (`checker/stream.rs`, `require_an_order`), with the same rule `list.sort()` is offered by: `has_an_order` in `builtin_methods.rs`, which the method table's `sort` entry now calls too. One rule for both, so a stream sorts exactly what a list can.
- The streaming spec (`docs/internals/effect-spec/08-streaming.md`) says what `"sorted"` means and that a built program refuses it.
- The lowering test `lowers_stream_split_merge_with_order_policy` sorted a stream of records; it now uses `"fair_round_robin"`, and still holds that `merge(...).ordered_by(...)` lowers to one `StreamMerge` with the named policy.

## Decisions

- **Reuse the list's comparison, not `<`.** `list.sort()` and `<` agree on `Int`, `Float` and text except at `-0.0` and `0.0`, which `<` calls equal and the list sort orders by the total order. A sort is the list's question, so the stream uses the list's answer, and the two can never put the same values in different orders.
- **What "sorted" means for a record: it is refused.** The brief asked to decide by what a list sort does. `list.sort()` on a list of records is refused by the checker (`sort_on_struct_list_is_rejected`): the language gives a record no order. Inventing one here (field by field in declared order, say) would make a stream sort what a list cannot, and a second place that defines an order. So a sorted stream of records is a compile error naming `ordered_by("sorted")`, the types it takes and the type it got. A type the checker does not yet know (`Unknown`) is let through, as it is elsewhere.
- **This changes what a program that compiled before does.** A program that sorted a stream of records now fails to compile. Its order was the JSON text of each record, which was wrong for any number field, so it was never a correct program; the refusal names the fix (`"fifo"` or `"fair_round_robin"`). The release notes should carry it under its own heading.
- **Sorting records by a named field is the stronger form,** for example `ordered_by("sorted", by: "n")`. That is new syntax and needs a proposal; it is filed, not built here.

## Native code

A built program does not run stream fan-out: code generation refuses `StreamSplitBy`, `StreamMerge` and `StreamOrderedBy` by name (#1378 found this; the native half is item 344). So there is nothing native to compare and no parity test. The checker refusal applies to both engines, since it runs before either. When the native half is built, it sorts with `corvid_runtime::list_order`, as a native list sort already does.

## Found

- **Sorting a stream of records by a field.** A record has no order, so `ordered_by("sorted")` refuses one; there is no way to sort a stream of records by, say, its `n` field. Stronger: a key, such as `ordered_by("sorted", by: "n")`, checked against the record's fields and the field's type as `split_by`'s key is.

## Tested

- With the fix taken out (`git apply -R`), in WSL: `cargo test -p corvid-vm --lib -- a_sorted_` failed `a_sorted_merge_orders_numbers_by_value` (got `[-1.5, 10.0, 2.5, 9.0]`); `a_sorted_stream_orders_text_as_text` passed, as expected, since byte order and JSON-text order agree on plain text. `cargo test -p corvid-types --lib -- a_sorted_stream` failed `a_sorted_stream_of_records_is_refused` and passed `a_sorted_stream_of_numbers_or_text_is_accepted`.
- With the fix, in WSL: `cargo test -p corvid-vm --lib` 348 passed, 0 failed, 1 ignored; `cargo test -p corvid-types --lib` 724 passed, 0 failed; `cargo test -p corvid-ir --lib` 50 passed, 0 failed.
- The number test also checks the stream's order equals `list.sort()` on the same values, and an `Int` merge (`2, 9, 10, 100`).

## Not tested

- No native run: a built program refuses `merge` and `ordered_by` by name, so there is no native side to compare.
- The learnings example was not run on its own; it is the shape of the new `Float` test.
- The whole workspace and the corpus were not run locally; CI runs them. A search found no other program or test that sorts a stream of records.
