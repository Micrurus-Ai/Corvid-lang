# A returned error is recorded apart from a failure

When an action returns one of the error cases it declares,

```corvid
action look(card: Int) -> Result<String, Missing> requires permission("board.edit"):
    if card == 0:
        return Err(Missing(card))
    return Ok("card " + card.to_string())
```

the person's record of the call says `returned`, not `failed`:

```json
{"status": "returned", "at_ms": 1766700000000, "error": {"card": 0}}
```

`error` is the case, as the reply carries it. `failed` is kept for a call that did not answer (a fault such as `10 / 0`, a passed limit, a stop), and its `error` is `{"public": ...}`, the sentence the caller was given. `corvid serve` and a built server record it alike. The activity panel says "Not done: Missing" for it.

A record written by an earlier release keeps `failed` for a returned error; it is not rewritten.

Not yet: a run started with `Prefer: respond-async` still ends `failed` for a returned error at `GET /runs/<run>`. Its own `returned` state comes later, on both servers together.
