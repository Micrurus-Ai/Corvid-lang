### A row crosses as its record's public JSON

**Why.** The second move of [tables in native code](../docs/proposals/tables-in-native-code.md) (issue #735). A built program hands the runtime a record as public JSON, the form it already uses for actions and routes. Nothing in the runtime could turn that into the row a table stores: the only conversion was the interpreter's, from its own values.

**What this change does.** `corvid_runtime::tables` gains `column_from_json`, `json_from_column`, `row_from_json` and `json_from_row`. They say how each field's JSON becomes what its column stores: a `Decimal` as exact text, a `Duration` as its nanoseconds, an `Instant` as text that sorts in time order, a zoned time with its zone, `Bytes` as the bytes, any other type as its JSON text, an absent value as a null column. A sealed `Secret` and an embedding do not cross this way and are refused by name. `DeclaredTable` gains `nullable`, which the conversion needs.

**Not what the proposal said, and why.** The proposal has the interpreter switch to this conversion in the same move. It is two steps instead. The interpreter's own conversion accepts a few things the public encoder may not (a bare value where an `Option` is declared, an `Int` for a `Float` column, a value still carrying a confidence), and switching before knowing they agree would risk changing what a running program does. So this change adds a test that holds the two together, and the switch is the next change, with the measurement. Until then there are two conversions, on purpose, with that test between them.

**Found on the way.** My first test asserted that a row's JSON fields come back in declaration order. They do not: the workspace keeps `serde_json` without `preserve_order` on purpose, so keys are in alphabetical order on every build, which is what makes a JSON column's stored text the same on the interpreter and in a built program. The assertion was wrong and is removed.

**Tested.** Seven unit tests of the conversion: each kind there and back, the kinds whose column is not the JSON text, what SQLite gives back for a `Bool` and a whole `Float`, each refusal's sentence, a record to a row and back. One test through a real program on the interpreter, `the_json_path_stores_and_reads_what_the_interpreter_does`: a table with text, numbers, optional values, a list, a nested record, money, instants, durations, zones and a zoned time, a full row and a bare one; the JSON path reads exactly the row the program got and would store exactly what the interpreter stored. On Linux, SQLite.

**Not tested.** Postgres, which CI runs for the same test. `Bytes` through a real program (unit test only). The cost of the JSON path, measured when the interpreter switches.

**Both tiers.** Interpreter side only by construction: this is what the native half will call.
