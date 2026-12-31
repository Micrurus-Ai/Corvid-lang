# A table whose fields have JSON names works on a built server

## What it is

`@json(key: "text")` on a field of a table gives the field another name in JSON; its column keeps the field's own. Two things broke on it:

- **A built server could not add a row to such a table.** The action answered `500`, and the log said "a `Expense` row has no `note`". The program ran under `corvid serve` and `corvid check` said nothing. Native code hands the runtime a row as its record's public JSON, and the runtime looked each field up by its column's name.
- **Under `corvid serve` a delete could not be undone:** `500 undo_failed`. The interpreter logs a changed row in the same form, and the undo read it back in the same wrong way.

The second was found by reading, in a review of #950. The first was found by its test, which runs on both servers. The review's reader had taken the built server to be right.

## What changed

A table's description, which both engines make from the declaration, now holds the JSON name of each field that has one. The one place that turns a row into its public JSON and back (`tables/row_json.rs`) uses it, so writes, reads, queries, undo and the row a conflict answers with all follow. A stored row that breaks its rule is still named by its column, as on the interpreter.

An earlier version of this change taught only the interpreter's log to use column names. It is not here: it would have left the built server as it was.

## What is left

A restored row is not held to its table's `where` rules. The same review says so, and it is not changed here.

## Tested

On Linux, on `corvid serve` and on a built server: `serve_activity_undo_rows.rs`. For a table without JSON names and one with, it adds and deletes a row, undoes both, and, for the second, reads the row back by a query over the named field and finds it answered under its JSON name. On the code before this change it fails on each server, as above. `built_server_undo.rs`, `tables_row_as_json.rs` and the runtime's 127 table tests pass, one of them new.

## Not tested

- Saving an edit, a `unique` conflict and a live page on such a table: they use the same two functions.
- PostgreSQL, Windows and macOS.
