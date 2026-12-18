# A built server undoes a reversible change

The second slice of [undo in a built server](../docs/proposals/undo-in-a-built-server.md)
(issue #949).

A built server now does what `corvid serve` does with a reversible
action:

- The route table marks an action reversible by the rule `corvid serve`
  reads (`parallel_profile::agent_undo_profile`).
- When a signed-in person's call to one begins, the runner keeps a change
  log for the run. A route runner serves one call, so the log is the
  process's, and the runtime's table writes record into it, as they
  record into a `corvid serve` run's.
- When the action answers with success, the entry keeps the rows it
  changed and offers undo, through one store method both servers call
  (`ActivityStore::offer_undo`).
- `POST /__activity/<id>/undo` goes to the runner. It checks the session
  (with its CSRF token), that the entry is the person's own and offers
  undo, and the person's authority for the action now. It then calls the
  runtime's undo over the program's declared tables. A `GET` to the same
  path is `405`.

The answers are `corvid serve`'s. Its undo steps moved into
`activity_feed` (`undo_requested`, `changes_to_undo`, `undo_answered`,
`not_undoable`), and both servers call them. `corvid serve`'s log lines
for a failed undo now start `corvid:` as the runtime's other lines do.
No status or body changes.

Found while writing the test: undoing an insert after undoing a later
save of the same row answers `409`. The first undo moved the row to a
revision of its own, so the second finds the row changed and keeps it.
Both servers agree, and it is the rule (a newer change is never
overwritten), so the test holds it.

Tested: `crates/corvid-cli/tests/built_server_undo.rs` sends the same
requests to `corvid serve` and to a built server, each on its own project,
database and stores. It compares every answer and the rows after every
step: undo restores a rename; a second undo is `422`; someone else's
entry is `404`; nobody signed in is `401`; `GET` is `405`; an insert is
undone; a newer edit makes the undo `409` and is kept.
`serve_activity_undo.rs` and `serve_activity_undo_rows.rs` pass unchanged.

Not tested: an assistant's call undone from a built server (recorded the
same way, through the same entry), PostgreSQL, and undo after the
person's access is revoked on a built server (the same `authorize` the
action's own call uses; `corvid serve`'s test holds it there).
