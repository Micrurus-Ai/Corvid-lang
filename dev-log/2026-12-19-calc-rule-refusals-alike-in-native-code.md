# Calc rule refusals alike in native code

Second step of decoded values in native code ([proposal](../docs/proposals/calc-refinements.md), step b).

## Found

The plan assumed the interpreter runs a calc rule wherever it decodes. It does so only for a request's input under `corvid serve`. `from_json` and a table's read refuse every value of a calc-refined field on both engines. Running the rule there would change what a program gets under `corvid serve`, which this work may not change, so it is filed on the backend roadmap as its own widening, with a release-notes heading when built.

## What changed

- `from_json` and `from_json_strict` gave the same refusal on both engines already, so a native build no longer refuses a program that uses them on such a type.
- A stored row with a calc rule, read back, stopped both engines, but native code left out "which the calc `valid_sku` has not checked here". Both decoders' sentences now come from `corvid_public_json::calc_rule_expected` and `calc_rule_unchecked`, and native code reads them the same way. A native build no longer refuses such a table.
- Still refused for native code, by the rule's name: a tool's or a model's answer, and a job's argument, until each is compared on both engines.

## Tested

- `calc_rules_native::from_json_refuses_a_rule_checked_field_alike_on_both`: both engines, same answer.
- `native_table_rows_as_stored::a_stored_row_with_a_calc_rule_fails_the_read_alike_on_both`: both engines, same words; native code's words differed before the fix.
- The runtime's stored-row sentence test, with a calc case; `calc_refinements`, `native_table_rows_as_stored` 3/3.

## Not tested

- A table query (`where`) over such a table, as opposed to `get`: it reads through the same decode.
