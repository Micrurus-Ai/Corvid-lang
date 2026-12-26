# A status no server answers is warned about

This page is the record the next release's notes copy under "what to change". It is not a release's notes by itself.

## What to change

A case of an error type can be written with `@status(code)`:

```corvid
public type LookupError:
    @status(404)
    | NotFound
    | Hidden(reason: String)
```

No server answers with that status yet. `corvid serve` and a built server answer every returned error the same way: `422`, or `409` for a `Conflict`, with the error in the body as `{"tag": "err", "err": ...}`. A route that returns `Err(NotFound)` is answered `422`, not `404`.

`corvid check` and `corvid build` now say so where `@status` is written, as the warning `W0703`:

> no server answers with `@status(404)` yet: a route or action that returns `LookupError.NotFound` as its error is answered 422, not 404

It is a warning: the program still compiles, builds and runs exactly as before. Nothing about what a server answers has changed.

What to do:

- **Keep it** if you want that status once servers answer it. The application contract keeps the number, so it takes effect then, and the warning goes away.
- **Remove it** if you do not.
- Either way, a caller tells which error it was from the body's `err`, not from the status.

## What did not change

No answer from either server changes. The application contract and the generated TypeScript client's `Meta` table still carry the number you wrote.
