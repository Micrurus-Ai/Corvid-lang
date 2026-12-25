# A reversible action with an embedding row runs

[Proposal](../docs/proposals/undo-of-a-row-with-an-embedding.md). Readiness item 365, found by Mac with #1257.

## What it is

Item 365 said a reversible action that writes a row holding an `Embedding<m>` fails on `corvid serve`. The new test, run on `main` before this change, showed it no longer fails: since #1257 the interpreter's public JSON leaves embedding fields out, and the runtime's one recording marks the change unrestorable on both servers. What the test did catch is that the person was told nothing: the entry's `undo` was `null`, the same as for an action that can never be undone.

Now the entry's `undo` is `{"available": false, "detail": "Undo cannot put back a `Passage` row yet, because it holds an embedding."}`, the activity panel shows that sentence, and asking to undo answers `422` with it. A row with a `Secret` gets the same treatment with its own reason. Both servers answer alike.

## Decisions

- **Marked unrestorable, not restored.** The column's stored form would let undo restore the vector exactly, and is small enough. But the log's rows are public JSON on both servers, and a built server's row JSON holds a vector as a handle into the running program. Storing vectors needs a form of its own written by both row bridges and read by undo. That is filed as the widening, in the proposal and in the PR for the readiness list.
- **One check, made before the JSON.** `DeclaredTable::why_undo_cannot_restore` holds the reason; `record_write_with` checks it and only then asks for the rows' JSON. The interpreter's JSON for such a row silently lacks the vector, so it is now never made for the log. `record_write`, which a built server calls, delegates to it, so the built server's code is unchanged.
- **The reason on the entry.** `ActivityStore::offer_undo`, the one both servers call, writes it; `activity_feed::undo_requested` answers the `422` with it.

## Tested

See the pull request.
