# Undo moves into the runtime

The first slice of [undo in a built server](../docs/proposals/undo-in-a-built-server.md)
(issue #949).

A built server runs reversible actions but records no changes and
offers no undo. The roadmap said both halves were the runtime's. Only
the recording was. Undo, the check that every row is still where the run
left it and the restore, lived in the interpreter over interpreter
values (`corvid_vm::undo_changes`), where a built server cannot call it.

It now lives in `corvid_runtime::tables::undo_changes`, over the
program's declared tables and rows as public JSON, through the same row
conversion a built program's table calls use (`tables::row_json`). The
interpreter's `undo_changes` builds the declared tables the changes name
and calls it, so `corvid serve` answers exactly as before. `key_columns`
moved from the native table exports into `row_json` so both callers share
one copy.

The roadmap's sentence is corrected: undo was not the runtime's until
now, and no built server attaches a change log yet. That is the next
slice, with a test that runs the same program under both servers.

Tested: `serve_activity_undo.rs` and `serve_activity_undo_rows.rs`, which
undo through `corvid serve` and check the restored rows and the `409`
conflict, pass unchanged; the runtime's table unit tests pass;
`cargo check --workspace --all-targets` passes.

Not tested: undo on PostgreSQL (the serve tests use SQLite), and a built
server, which does not undo yet.
