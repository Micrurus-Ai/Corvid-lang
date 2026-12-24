# Undo says when it cannot put a change back

A reversible action can write a row that holds an embedding, on `corvid serve` and on a built server alike. Undo cannot put that row back yet, and the person is told so: their activity entry reads

```json
"undo": {"available": false, "detail": "Undo cannot put back a `Passage` row yet, because it holds an embedding."}
```

and `ui.activity_history` shows that sentence where an Undo button would be. Asking to undo it anyway answers `422` with the same sentence. A row holding a `Secret` is treated the same way, with its own reason; that one stays, because the change log would otherwise hold the secret.

Undo of a row with an embedding is planned: [undo of a row with an embedding](../docs/proposals/undo-of-a-row-with-an-embedding.md).
