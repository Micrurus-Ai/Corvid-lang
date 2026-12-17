# A built program writes a table's row

2026-12-17. Issue #787, part of #735. Slice 4 of [tables in native code](../docs/proposals/tables-in-native-code.md); the runtime's entry points are Desktop's (`corvid_table_insert`, `_add`, `_save`, `_delete` in `crates/corvid-runtime/src/ffi_bridge/table_exports.rs`).

## What was built

- `lowering/table_call.rs` lowers every table operation through one function: the arguments as public JSON (the row for `insert`, `save` and `delete`, each value for `add`, the key values for `get`), the operation's entry point, and the plan of the checker's type. That type is `Result<Row, Conflict<Row>>`, or the plain row for `add` on a table with no `unique` rule; native code has read a conflict from JSON since #770.
- The driver accepts the four writes on a table `corvid_ir::table_not_native` accepts. Only a query is still refused by name.

## Decisions

- **`add` holds each value against its field's rule before the runtime writes it.** `add` takes the row's values one by one, so no record is built anywhere to hold the rule. The interpreter holds each argument against its field one by one too. Native code calls `hold_refinement`, the check it runs for every other refined field, whose sentence is the interpreter's. Considered and set aside: the runtime builds the record and checks the rule, which would need the rules carried in `DeclaredTable` and a third copy of the sentence; or native code builds the record first, which needs the numbered key filled by the runtime. Agreed with Desktop on 2026-12-17.
- A `not_blank` rule is no longer refused in native code (#793, with its own both-ways test), so `add` on a table with such a field goes through the same `hold_refinement`. No table test here has a `not_blank` field; that is under "Not tested".

## Tested

- `crates/corvid-driver/tests/native_table_writes.rs`: 4 passed on SQLite. Every write and each conflict, on three tables (a key the program gives; a numbered key with a `unique` rule and a field rule; a numbered key with neither), runs on the interpreter and as a built binary, each on its own database made by the same migration; the answers match, including the number a refused `add` uses up, and the binary frees what it made. A value outside its rule stops `add` with the same sentence on both. A key of two columns, and a stored row that breaks its rule, read the same both ways.
- `native_table_reads.rs`: 6 passed, its write refusal turned into a query refusal.

## Not tested

- Postgres, which CI's Postgres job runs.
- An undo of a built action's writes and a live page's update after a built program's commit: both are the runtime's (`DeclaredTable::record_write`, `live_key`), and Desktop's unit tests hold them; no both-ways test yet.
- `add` on a table with a `not_blank` field: the check itself is held by #793's both-ways test, not by a table test.
