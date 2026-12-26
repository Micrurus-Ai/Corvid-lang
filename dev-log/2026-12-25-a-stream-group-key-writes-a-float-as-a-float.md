# A stream's groups follow `==`, not a text of the field

Market-readiness item 495, found by #1375 (item 333).

## What was wrong

`stream.split_by("field")` on the interpreter grouped elements by a text of the field: Rust's `to_string()` for a `String`, `Int`, `Float` or `Bool`, and JSON text for anything else. For a `Float` that was a third way of writing one, beside `float_text` (#1375) and JSON, and it writes `2.0` as `2`.

The text was never shown to a program, so the visible fault was not the `2`. It was that two values `==` calls equal could land in different groups:

- `0.0` and `-0.0` are equal under `==` (and are one key in a map), but their texts are `0` and `-0`, so they made two groups.
- The `Decimal`s `1.0` and `1.00` are equal under `==`, but their JSON texts differ.

An `Int` and a `Float` could not collide: the checker gives a field one type, so one `split_by` never sees both.

## What changed

- `split_by` keys its groups by the field's value, through `MapKey`, the key a Corvid map already uses. Its hash agrees with `==`, so two elements share a group exactly when their fields are `==`. Groups still come in the order their first element arrived (`IndexMap` in place of a `BTreeMap` of text plus an order list).
- `MapKey::stored` (in `value/map_key.rs`) is the one place that turns a value into a stored key, snapshotting a record, list or other compound value so a later change to it cannot move it between groups. The map in `value/cells.rs` now calls it in place of its private `stored_key`.
- The streaming spec (`docs/internals/effect-spec/08-streaming.md`) says how groups are formed and that a built program refuses `split_by`.

## Decisions

- **Key by the value, not by a better text.** The brief offered calling `float_text` for the key. That would make the key's text match how a `Float` prints, but it would keep `0.0` and `-0.0` (`0.0` and `-0.0` in `float_text`) in two groups, and keep the JSON path for every other type. The language already has one answer to "are these the same key": `==`, with `MapKey` as its hashed form. Grouping is the same question a map asks, so it uses the same answer. Every precedent agrees: SQL `GROUP BY`, Python's `dict`, and JavaScript's `Map` all put `0.0` and `-0.0` together.
- **No text for a group key at all.** Nothing shows a group's key to a program, so a text form would only be a second place for the rule to drift.

## Every other place a `Float` becomes text

I searched `corvid-vm` and `corvid-runtime` for a `Float` or `f64` turned into text with `to_string()`, `format!` or `write!`:

- `value/display.rs` and `repl_display.rs` already call `number_text::float_to_string`, which calls `float_text`.
- `corvid-runtime/src/otel_schema.rs` writes a float attribute with six decimal places (`{value:.6}`). It is the OpenTelemetry export format of a measured number, not a Corvid `Float` a program prints, so it stays.
- The money messages that looked like floats (`approver budget ${budget}`) are `Decimal`s.

No other site was found.

## Native code

A built program does not run `split_by`: `corvid-driver/src/native_ability.rs` refuses it (`StreamLoweringNotImplemented`) and code generation refuses `StreamSplitBy`, `StreamMerge` and `StreamOrderedBy` by name. So there is nothing native to compare, and no parity test. The native half of stream fan-out was already open before this change; this change does not add to it. When it is built, it must group by the same rule (`==`).

## Found

- **`merge(...).ordered_by("sorted")` sorts elements by their JSON text** (`sort_chunks` in `interp/stream_ops.rs`). Why it matters: as text, `{"n":10}` comes before `{"n":9}`, and a `Float` field sorts by its JSON digits, not its value, so "sorted" is not the order a reader expects. Stronger: sort by the language's own ordering of the values, field by field, and refuse a type with no ordering at compile time.

## Tested

- `cargo test -p corvid-vm --lib -- split_by` in WSL with the fix taken out: the new test `split_by_a_float_field_groups_values_that_are_equal` failed (`["a", "e", "b", "c", "d"]`: four groups, `-0.0` apart from `0.0`); the existing `split_by` test passed.
- `cargo test -p corvid-vm --lib` in WSL with the fix: 346 passed, 0 failed, 1 ignored. This includes the new test, the existing `split_by` test and `map_key`'s tests.
- The learnings example was not run on its own; it is the same program shape as the new test.

## Not tested

- No native run: a built program refuses `split_by`, so there is no native side to test.
- The `Decimal` case (`1.0` and `1.00` in one group) is held by `map_key`'s own test that the two are equal and hash alike, not by a `split_by` test.
