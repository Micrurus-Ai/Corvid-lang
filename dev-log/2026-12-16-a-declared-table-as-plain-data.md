### A declared table as plain data, in the runtime

**Why.** The first move of [tables in native code](../docs/proposals/tables-in-native-code.md) (issue #735). Every table operation addresses its table through a `TableRef`. The interpreter built one from the program's own types each time, in `table_target` and `column_kinds`. A built program does not carry those types, so it had nothing to build one from.

**What this change does.** `corvid_runtime::tables::DeclaredTable` is the declaration as owned data: name, keys, columns, how each is stored, `unique` rules, `grounded`, and its database. `DeclaredTable::from_ir` makes one from a declaration and `target(transaction)` gives the `TableRef`. The interpreter's five table paths, undo, re-keying and the start-up check use it, and its own `table_target` and `column_kinds` are gone. The type reads and writes as JSON, which is how the compiler will put it into a built program; `ColumnKind` gained the two derives for that. It names a key's secret and a location's environment variable, never a value.

No behavior changes. The interpreter now copies a table's names once per operation where it borrowed them; that is a few small allocations beside a database round trip, and is measured with the row conversion, the next move.

**Tested.** Three new tests in the runtime: the type reads back from JSON as written and holds names only; the target is the declaration on its engine; an engine the runtime does not run is named with the sentence the interpreter gave. The interpreter's table tests pass unchanged (6, SQLite). `cargo check` of the interpreter and the command, with no warning. On Linux.

**Not tested.** Postgres, re-keying and undo, which CI runs. The cost of the copies, measured in the next move.

**Both tiers.** Interpreter only by construction: this is what the native half will read.
