# A built program reads a table's row

2026-12-17. Issue #780, part of #735. Slice 2 of [tables in native code](../docs/proposals/tables-in-native-code.md); the runtime's entry points are Desktop's (`crates/corvid-runtime/src/ffi_bridge/table_exports.rs`).

## What was built

- At start-up a built program hands the runtime the tables its operations reach (`corvid_register_tables`). Each is the runtime's own `DeclaredTable`, written with `serde_json` from the program as checked, before any native pass changes a record's field types (`crates/corvid-codegen-cl/src/native_tables.rs`). A table's number is its place in that list, in the order the program first reaches it.
- `Table.get(key)` lowers to `corvid_table_get` with that number, one public-JSON text per key value and the plan of `Option<Row>` (`crates/corvid-codegen-cl/src/lowering/table_call.rs`).
- Which tables native code reads is one rule, `corvid_ir::table_not_native`, which the driver asks before it builds. Desktop's registration check reads only what a `DeclaredTable` shows, and a `Grounded<T>` column is stored as JSON, so only the rule over the record's types can see it; Desktop's check names the rule, and a test holding the two together follows once both are on main.

## Decisions

- **A database's failure stops the program, and a `try` that reaches a table is refused.** A database's failure is an outage (`FailureKind::Database`), which `try` catches on the interpreter. The native expansion hoists and tests failing calls, and a table operation is not a call. Teaching it was a larger change than this slice, touching the outage plan, the expansion and the ownership pass. The narrow form refuses by name instead of degrading: the outage plan gives a table read a reason (`it reads table ..., whose failure native code cannot catch yet`), so a `try` reaching one runs on the interpreter, and after the call native code stops on a held outage, as an uncaught one stops the interpreter.
- **Only a built program's `main` reads tables.** A library needs its host to read the failure as the call's status, and a built server must check its tables before it listens (#730). Both refuse the read by name in the code generator; the widening is the first open item under K6 on the roadmap.
- **The numbering lives with the code generator, the description with the runtime.** The program's tables could be listed by the driver's `program_tables`, but that reads the source again and the code generator cannot depend on the driver. Walking the program's own table operations gives the same tables in an order the call sites share.

## Three tiers

The backend's table code is the interpreter's: the same SQL, revision and recording (`table:Shelf.get`). The interface gets nothing new to write: a page built from a read shows the same row from a built program. An assistant calling an action that reads a table gets the same answer on either tier.

## Found on the way

- `corvid run` picks native code whenever the driver allows it, so opening `get` in the driver changes the tier of every table program that only reads. That is the intent, and it is why this lands only after the runtime's entry points.

## Tested

- `crates/corvid-driver/tests/native_table_reads.rs`: 6 passed on SQLite. The read runs on the interpreter and as a built binary, each on its own database made by the same migration and filled by the same rows; the answers match and the binary frees what it made. Five more hold the refusals by name: a `Secret` column, a `Grounded` column, a write, a `try` around a read, and a plain read that is accepted.
- `corvid-codegen-cl --lib native_tables`: 2 passed (numbering in first-reached order; no table, no registration).
- By hand: the same program against a database with no table gives the same message on both tiers.

## Not tested

- Postgres: the both-ways test runs there only when `CORVID_TEST_POSTGRES_URL` is set, which CI's Postgres job does.
- A key of several columns, an `Embedding` column's refusal, and a row that breaks its record's rule: listed under K6 on the roadmap.
- The recorded table steps were not compared between the tiers; the runtime records both through the same `table_get`.
