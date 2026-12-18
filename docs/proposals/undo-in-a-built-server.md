# Undo in a built server

Status: proposed 2026-12-18, building.

## What is missing

Under `corvid serve`, a reversible action called by a signed-in person
records the table rows its run changes. The person's activity entry then
offers undo, and `POST /__activity/<id>/undo` puts every row back in one
transaction, or answers `409` with the current rows when a newer edit
got there first. A built server (`corvid build --target=server`) runs
the same actions and records the same activity entries. It records no
changes, offers no undo, and does not serve the undo route. So a person
who can undo a mistake under `corvid serve` cannot once the application
is deployed natively.

The roadmap said both halves were "the runtime's (`DeclaredTable::record_write`,
`live_key`) and held only by its unit tests". Recording is the runtime's.
Undo is not: it lives in the interpreter (`corvid_vm::undo_changes`),
over interpreter values, where a built program cannot call it.

## The three tiers

- **Backend.** The change log, the check that every row is still where
  the run left it, and the restore move into the runtime, over the
  runtime's own table description (`DeclaredTable`) and rows as public
  JSON. Both servers call that one implementation.
- **Interface.** Nothing new to write. The activity feed a page reads
  (`ui.activity`) already shows `undo: { available: true }` and calls the
  route. It starts working against a built server, with the same answers.
- **AI.** An assistant acting through a person's grant has its calls
  recorded as the assistant's. The person can undo an assistant's
  reversible change from a built server as from `corvid serve`, which is
  the point of recording it.

## Design

A program, unchanged:

```corvid
effect board_write:
    reversible: true

@action
agent rename(card: Int, title: String) -> Result<Card, Conflict<Card>> uses board_write requires signed_in:
    ...
```

1. **Undo moves to the runtime.** `corvid_runtime::tables::undo_changes(runtime,
   tables, changes)` takes the program's declared tables and the net
   changes, opens one transaction on their database, checks every row
   against the revision the change left, and restores each row with the
   runtime's writes, reading and writing rows as public JSON
   (`tables::row_json`). It answers `Undone` or `Conflict(rows)`. The
   interpreter's `undo_changes` becomes a call to it, with the tables read
   from the program. No answer under `corvid serve` changes; its undo tests
   hold that.
2. **A built action records its changes.** The route table marks a
   reversible action, by the rule `corvid serve` uses
   (`parallel_profile::agent_undo_profile`). When a signed-in call to one
   begins, the runner gives its runtime a change log. When the action
   answers with success, the runner sets the entry's changes and
   `undo: { available: true }`, as `serve_cmd/activity_log::changed`
   does, and that step moves to the runtime so both servers call it.
3. **A built server serves undo.** `POST /__activity/<id>/undo` is sent to
   the runner. The runner checks the person is signed in and owns the
   entry, checks the action's `requires` for them now, calls
   `undo_changes` with the program's declared tables (the list the runner
   already checks at start), and answers as `corvid serve` does: the
   entry, `409` with `Conflict.Changed`, or `422 not_undoable`.

## Alternatives

- **Keep undo in the interpreter and copy it into the runner.** Two
  copies of a check that decides whether a newer edit is overwritten.
  Refused under the single-source rule.
- **Refuse reversible actions at build.** Narrows instead of building;
  the activity feed would offer undo under one server and not the other.

## Slices

1. Undo in the runtime, the interpreter calling it. No behavior change.
2. A built server records a reversible action's changes and serves undo,
   held by a test that runs the same program under both servers: rename,
   undo, the row back; rename, edit again, undo answers `409`.

## Stability

No program's source or data changes. The activity store's format does
not change: both servers write the same `changes` and `undo` fields.
