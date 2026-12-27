# A run that returned an error says so

A run started with `Prefer: respond-async` whose action returns one of the error cases it declares,

```corvid
action look(card: Int) -> Result<String, Missing> requires permission("board.edit"):
    if card == 0:
        return Err(Missing(card))
    return Ok("card " + card.to_string())
```

ends with the state `returned` at `GET /runs/<run>` and on its progress stream, not `failed`:

```json
{"run": "r…", "state": "returned", "result": {"status": 422, "body": {"tag": "err", "err": {"card": 0}}}}
```

`result` is the reply the call would have had. `failed` is kept for a run that did not answer: a fault such as `10 / 0`, a passed limit, a provider that stayed down. The person's record of the call says `returned` too, so a run and its record agree.

- `corvid act --server` on a durable action stops following a run that ended `returned`, prints the error with that word, and exits 1. Only `succeeded` exits 0: the action did not do the work asked, so a script that chains on the command does not go on.
- A page's run progress says "Not done: Not found." (the case, in the activity panel's words), or "Not done (HTTP 422)." when the reply names no case, and shows the error.
- A durable run stored by an earlier release says `failed` for a returned error, and is read as it was written.
- A client of the run protocol that waits for `succeeded`, `failed` or `cancelled` must add `returned`.
