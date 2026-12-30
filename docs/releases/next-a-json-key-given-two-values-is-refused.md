# A JSON key given two values is refused

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

**A JSON body that gives a key two values is answered `400`, where it was accepted and the last value kept.** On `corvid serve` and on a built server.

| Sent | Before | Now |
| --- | --- | --- |
| `{"title": "", "title": "Dune"}` to a route or an action | `200`, with `Dune` | ``400``, ``"`title`: Give one value here."`` |
| the same key twice deeper in the body, in a record, a list or a map | `200`, with the last | `400`, naming the place: `lines[1].quantity` |
| an assistant's `tools/call` with an argument twice | ran with the last | a tool error naming the argument |
| an assistant's call with two `name`s or two `id`s | the last was used | JSON-RPC error `-32600`, naming the key |
| `POST /__delegations` with `"mode"` twice | the last mode was granted | `400`, and no grant is made |
| `corvid act --json` with a key twice | ran with the last | refused, and nothing runs |
| `corvid jobs enqueue` or `corvid jobs schedule add` with a key twice in `--payload` | stored with the last | refused, and nothing is stored |

**Why.** Such a body says two things. Whatever stands in front of your program may read the first value while your program reads the last, so a value can be shown to a check and another one used. A form with a field given twice has always been refused; JSON now is too, in the same words.

The refusal is a refused input like any other: the key's place is in the `refused` list. The values it was given are not repeated in the answer or in a log.

**What to do.** Nothing, unless a client of yours sends a key twice. JSON made by a library never does; look at JSON put together by hand.

**What did not change.** A `verified` route still reads a provider's signed body with its last value, and so does `T.from_json(text)`. A model's reply and a tool's result are read as before.
