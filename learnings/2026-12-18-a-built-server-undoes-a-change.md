# A built server can undo a reversible change

2026-12-18

Under `corvid serve`, when a signed-in person calls an action whose every
step can be undone, their activity entry offers undo, and
`POST /__activity/<id>/undo` puts back the rows the action wrote.

A server built with `corvid build --target=server` now does the same,
with the same answers:

- `200` and the entry, its `undo` marked `undone`, when every row is
  back.
- `409` with the current rows as `Conflict.Changed` when someone changed
  a row since. Their edit is kept.
- `422 not_undoable` when the change was undone already or cannot be.
- `404` for an entry that is not yours, `401` when nobody is signed in.

Undoing is calling the action again, so your authority for the action is
checked at the time you undo.
