# Named records and table calls in a match arm, in a built program

2026-12-17. Issue #894.

## What changed

- `corvid_codegen_cl::lowering::expr::constructors::lower_named_struct_literal` builds `T { field: value, ..base }`. It follows the interpreter's order: the spread is lowered first and borrowed as a field read borrows its record. The named fields are lowered in source order and taken into the record. Then each named field's rule is checked. The fields the source leaves out are copied from the spread, each with a reference of its own.
- The rule order matches the interpreter's. It checks every field in the order the record holds them: the declaration order with a spread, and the source order without one. A field from the spread already holds its rule, so native code checks only the named fields, in that same order.
- `result_match::operand_supported` takes a named record, a table call, `Ok`, `Err`, `Some` and `None` in a `match` arm. Each takes or borrows its operands and releases its own temporaries, as a call in an arm already did.
- The native scan (`native_ability.rs`) no longer refuses a named record. It scans the fields and the spread. Its old reason, `NamedStructLiteral`, is gone: a grounded base reaches the IR already unwrapped to the plain record, so no named record is left that native code cannot build.

## Found and fixed on the way

The ownership analysis (`dataflow/cfg.rs`) counted a named field's value as borrowed, but the record keeps it. While native code refused named records, that was never reached. It is now taken, as a positional constructor's argument is, so a name passed as a field is duplicated when it is used again.

## Tested

- `crates/corvid-driver/tests/named_records.rs`: four ways of writing a named record (all fields out of order, a spread that is a name, a spread that is a call, a whole number in a `Float` field), written out as JSON and compared between the interpreter and a built binary, with allocations equal to releases. Also a named field outside its rule, with and without a spread, stops both with the same sentence.
- `native_table_writes.rs::a_row_changed_and_saved_in_a_match_arm_is_the_same_on_both`: the starter board's `move_card` shape on SQLite, compared both ways with an allocation count, plus a refused field inside that arm.
- Both new tests failed before the change (native code refused the named record) and pass after.
- `native_ability.rs::each_interpreter_only_form_is_refused_by_its_own_name` now holds that named records, including from a grounded base, are native.

## Not tested

- The starter board end to end in a built server: it is still refused at `atomic:` in `add_planned` (issue #735).
- A named record inside a `match` arm that also holds another `match`: nested matches in an arm are still refused, as before.
