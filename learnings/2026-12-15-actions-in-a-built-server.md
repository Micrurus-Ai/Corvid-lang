# 2026-12-15: a built server serves actions

`corvid build --target=server` now builds a program that declares actions, and the server answers `POST /actions/<name>` as `corvid serve` does.

```
action rename(card: Int, title: String, by: Caller) -> String requires permission("board.edit"):
    return title + " by " + by.id
```

```
POST /actions/rename   {"card": 3, "title": "Ship it"}     ->  200 "Ship it by ana"
POST /actions/rename   card=3&title=Ship+it  (a form)      ->  200 "Ship it by ana"
GET  /__activity                                           ->  what ana's actions did, newest first
```

- The input is JSON or a form. One parameter of a declared type is the whole input; anything else is one field per parameter. A `Caller` parameter is the signed-in caller, never input.
- A signed-in person's calls are recorded under `CORVID_SERVE_DATA_DIR`, in the file `corvid serve` writes, so both servers show one history. A call that fails or runs past `CORVID_HANDLER_TIMEOUT_MS` is recorded as failed.
- Not in a built server yet, and answered `501` with a code naming it: an assistant's grant (`Authorization: Bearer`), a run receipt (`Prefer: respond-async`), and a page in answer to a browser's form. `/mcp` and undo are not served. Use `corvid serve` for those.
- Refused at build, by name: an action that asks for approval, answers a stream or runs as a durable job, and a program with `retries answered for:`.
