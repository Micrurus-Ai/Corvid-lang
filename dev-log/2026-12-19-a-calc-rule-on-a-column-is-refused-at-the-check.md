# A calc rule on a table's column is refused at the check

## Why

An outside tester wrote a rule of their own on a table's column (readiness item 230):

```corvid-fragment
calc money_amount(d: Decimal) -> Bool:
    return d > 0 and d.scale() <= 2

table Recipe:
    key id: Int numbered
    batch_cost: Decimal where money_amount else "Write a cost with at most two decimal places"
```

`corvid check` said "no errors", the migrations ran, and every `Recipe.add(...)` then failed when it ran, for a value the rule accepts. Reproduced on the interpreter before the change, with `Recipe.add(cost)` for a `cost` of `19.99`: the check gave no errors, and the run stopped with

```
a stored `Recipe` row breaks `Recipe.batch_cost` must be money_amount: it holds "19.99", which the calc `money_amount` has not checked here
```

The types chapter said such a value cannot be a table row yet and that a tier that cannot run the rule refuses the program. The program was not refused: it was let through and failed every time.

## The choice

A row is written through the program, which runs the rule, and then read back, which decodes it. No decoder runs a calc rule yet, on either engine: the interpreter's is `corvid_vm::conv::refinement_breach_of`, and a built program's is in `crates/corvid-runtime/src/ffi_bridge/table_exports.rs`. Both refuse every value of such a field, with one sentence (`corvid_public_json::calc_rule_unchecked`).

Two ways were open.

1. Make a table's row run the rule on both engines. The interpreter's half is in this session's area; the native half is in `ffi_bridge/table_exports.rs`, which is the native session's. A feature is done when both engines run it, so the interpreter's half alone is not a fix, and it would make the two engines disagree about the same program.
2. Refuse the column at the check, by name, with what to write instead. Both engines share the check, so neither is handed a program it cannot run.

The second was taken. It is a narrowing, stated as one where a developer reads it, and its widening is already on the backend roadmap ("`from_json`, a table's row, a tool's answer, a model's answer and a job's argument run no calc rule, on either engine"), which now says the refusal is removed when a row runs the rule.

## What changed

- `crates/corvid-types/src/checker/tables.rs`: a column whose rule is a calc is refused where the table's rules are checked, with `E0404`, the code a rule that does not fit its field already has (a calc on a parameter is refused the same way). The message names the column, the calc, and the record to write the rule on:

  ```
  field `batch_cost` on `Recipe`: a table's row cannot run a rule of your own yet, so `where money_amount` cannot go on a column. Write the rule on the record a form or an action takes, `type NewRecipe:` with `batch_cost: Decimal where money_amount`, and make the row from it; a range, a length and `not_blank` work on a column
  ```

- `crates/corvid-types/src/checker.rs`: `check_field_refinements` asks its caller whether a calc rule is refused for this declaration; a record answers no, and its rules are checked as before.
- `crates/corvid-driver/tests/native_table_rows_as_stored.rs`: `a_stored_row_with_a_calc_rule_fails_the_read_alike_on_both` held that both engines stop every read of such a row. That program no longer passes the check, so the test now holds that the check refuses it for a run and for a build, with the same words (`a_column_with_a_calc_rule_is_refused_before_either_engine_reads_a_row`). The sentence both decoders share (`calc_rule_unchecked`) stays, held by the runtime's own stored-row test.
- `docs/book/05-types.md`, `docs/reference/field-rules.md`, `docs/reference/what-works-today.md`, `docs/backend-ai-roadmap.md`: say what is true now. The first two also said a native build refuses a program that reads such a type from a tool's or a model's answer or a job's argument; that refusal went on 2026-12-19, and both pages now say what happens there on both engines.

## Does this break a program that worked?

No program with such a column could read or write a row, so none worked. A program that declared the column and never touched the table did pass the check and now does not; the message says what to write.

## Found and not changed

- `T.from_json` on a type with a calc rule has the same shape: the check passes and every call answers `Err`, for a value the rule accepts. It is a typed value and not a stopped run, both engines agree (`calc_rules_native::from_json_refuses_a_rule_checked_field_alike_on_both`), and refusing it at the check would refuse programs that decode such a type and handle the `Err`. The same holds for a tool's answer, a model's answer and a job's argument. It is written on the backend roadmap item above, not changed here.
- A column whose type is a record that holds a calc rule (`part: Part`, with `type Part: sku: String where valid_sku`) still passes the check, and on the interpreter every read of the row stops with "column `part` of table `Item`: at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found "SKU-1"". Refusing it needs a walk of the column's type that the checker does not have. Filed on the backend roadmap beside the item above; not run in a built program.

## Tested

Run in WSL on the shared target, with the changed files touched before each build.

- `calc_refinements::a_rule_of_your_own_on_a_tables_column_is_refused_at_the_column`: the tester's table is refused with the message above; `between`, `len_between and not_blank` on columns and the calc rule on `type NewRecipe` beside them give no errors. With the checker change taken out it failed, the check giving no errors; with it, it passes.
- `native_table_rows_as_stored::a_column_with_a_calc_rule_is_refused_before_either_engine_reads_a_row`: `compile_to_ir` and `build_native_to_disk` both refuse with the same one message, and no binary is made.
- `calc_refinements`: 8 of 8. `corvid-types` unit tests named for tables and refinements: 42 passed.
- `book_snippets_compile`, `text_that_is_not_blank` and part of `calc_rules_native` in `corvid-driver`: 15 passed.
- `cargo check --workspace --all-targets`: passes.

## Not tested

- The whole suite, which the pull request's checks run. The other tests of `native_table_rows_as_stored`, the `corvid-cli` tests and the documentation drift tests were not run here.
- `corvid check` on the tester's file by hand from the command line: the check was run through `compile_to_ir`, which the command calls.
- `docs/reference/errors.md` was not regenerated: no error kind was added or reworded, so its page does not change.
