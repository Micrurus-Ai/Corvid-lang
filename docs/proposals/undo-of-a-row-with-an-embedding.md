# Undo of a row with an embedding

A reversible action may write a row that holds an `Embedding<m>`:

```corvid
table Passage:
    key id: String
    text: String
    meaning: Embedding<minilm>

action remember(id: String, text: String) -> String requires permission("notes.edit"):
    return match Passage.insert(Passage(id, text, minilm.embed(text))):
        Ok(kept) -> kept.id + " r" + kept.revision.to_string()
        Err(_) -> "taken"
```

The readiness list recorded that the action failed on `corvid serve`: the interpreter wrote the row as public JSON for the change log before the runtime could say the table is one undo cannot restore, and public JSON has no form for an embedding. On `main` before this change it no longer failed. Since #1257 the interpreter's public JSON leaves a record's embedding fields out, and the runtime's one recording, `DeclaredTable::record_write`, marks the change unrestorable on both servers. Two weaknesses were left:

- The interpreter still made the row's JSON first, and that JSON silently lacks the vector. Only the order of two checks kept a row without its vector out of the log.
- The person was told nothing. The entry's `undo` was `null`, the same as for an action that can never be undone, and asking to undo answered "this change cannot be undone, or already was".

## Decision

The action runs on both, and its change is marked as one undo cannot put back yet. The person is told so:

- The activity entry's `undo` is `{"available": false, "detail": "Undo cannot put back a `Passage` row yet, because it holds an embedding."}`. The activity panel shows the reason where an undo would be.
- Asking to undo it answers `422`, `not_undoable`, with the same reason.

A row with a `Secret` column says the same way that undo cannot put it back, because it holds a secret. That is the design, and stays: the log would hold the secret. The embedding case is a narrowing, and says "yet".

The reason is made once, in `DeclaredTable::why_undo_cannot_restore`, and the one recording, `DeclaredTable::record_write_with`, checks it before asking for the rows' JSON. The interpreter hands it the JSON lazily, so a row whose JSON would lack its vector is never made for the log. A built server calls `record_write`, which delegates to the same recording. `ActivityStore::offer_undo`, which both servers call, writes the reason on the entry.

## Alternatives

- **Store the vector in the log, so undo restores it.** The column's stored form (`corvid_runtime::embedding_column::column_value` and `vector_from_column`) is exact: the model's identity and the numbers as 32-bit floats. It is small enough: 1.5 KB for 384 numbers, 6 KB for 1,536. This is the stronger design, and the widening below. It is not done here because the log's rows are public JSON on both servers, and a built server's row JSON carries a vector as a handle into the running program, which means nothing once the run ends. The log needs a form of its own for a vector, written by both servers' row bridges and read back by the runtime's undo, which must reach the model's identity. That is a change to the built server's row bridge and to undo, with its own test on both engines.
- **Leave the entry's `undo` `null`, as before.** The person sees no undo and no reason, and asking answers "this change cannot be undone, or already was". Rejected: the person should know why before they look for a button.
- **Refuse the action at compile time.** A reversible action that writes an embedding table would be refused. Rejected: the write is fine; only its undo is missing, and the action is useful without it.

## Widening

- [ ] Undo puts back a row with an embedding: the change log keeps each vector in the column's stored form, both servers write it, and the runtime's undo restores it, checked against the model's identity. Proof: the test below, with the undo restoring the row on both servers.

## Three tiers

- **Backend:** the runtime decides, once, which tables undo can restore.
- **Interface:** the activity panel shows the reason where an undo would be.
- **AI:** an assistant reading the activity feed reads the same reason, as typed data, before it offers to undo anything.

## Proof

`cargo test -p corvid-cli --features local-models --test a_reversible_action_with_an_embedding_row_runs`: the action on `corvid serve` and on a built server, each on its own database, with a local model the test writes. The answer, the entry's reason, the `422` and the rows kept are compared between the two.
