# A rule inside a table column is named alike by both engines

**What changed.** A table column can hold a record, such as `part: Part` where `Part` has `sku: String where valid_sku`. When a stored row of that table is read back and a rule inside the record refuses the value, the two engines said different things:

- interpreter: ``column `part` of table `Item`: at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found "SKU-1"``
- built program: ``a stored `Item` row breaks `Item.sku` must be valid_sku: it holds "SKU-1", which the calc `valid_sku` has not checked here``

The built program's sentence named a field `Item` does not have. It took the last key of the decode path as the column, which is right only for a rule on the column itself. It now finds the row's column in the path. When the path goes on past that column, it says what the interpreter says: the column, then the decode's own words with the path taken from that column. This holds for any rule inside a record or list column, not only a calc rule. A rule on the column itself is said as before.

**Why now.** #1045 makes `corvid check` refuse a calc rule written on a column. That retired the only test holding that both engines refuse a stored row's calc-checked value alike. A record column holding a calc rule still passes the check (filed in #1045), so this test keeps the runtime refusal held on both engines, and it found the difference.

**Tested.** `a_stored_record_column_with_a_calc_rule_fails_the_read_alike_on_both` in `crates/corvid-driver/tests/native_table_rows_as_stored.rs` runs the program on the interpreter and as a built binary. It failed before the change with the two sentences above, and passes after. `a_rule_inside_a_column_is_named_from_that_column` (unit) holds the sentence for a row read alone, inside a write's `ok`, and inside a list. The other tests in the file still pass. Not tested: a Postgres database (the both-engines test runs on SQLite).
