# `-0` is held to a number's range

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

`-0` sent in a JSON body for an `Int` is the whole number 0, and a range on that `Int` is now held on it. Before, the range was not checked for `-0`, so a handler ran with a value its rule refuses. This holds for a route's body, an action's JSON input (as its whole input or by its parameters) and an optional field, on `corvid serve` and a built server alike:

```corvid
type Pick:
    n: Int where between(1, 30)

action by_parameter(n: Int where between(1, 30)) -> Int requires anyone:
    return n
```

| Sent | Before | Now |
| --- | --- | --- |
| `{"n": -0}` to a route or an action that takes a `Pick` | `200`, and the handler ran with `0` | `400`, refused at `n`: `Write a number between 1 and 30.` |
| `{"n": -0}` to `by_parameter` | `500`, `"error": "handler_failed"` | `400`, the same refusal |

The refused entry is the one `{"n": 0}` gets, with the number named as it was sent: its `found` is `-0`. A query's and a form's `n=-0` were already refused this way. A range that holds zero (`between(0, 30)`) still takes `-0`, as 0.

## Who is affected

A caller that sends `-0` for a whole number whose range leaves zero out. It was answered as if the value were allowed; it is now answered `400`.

## What to do

Nothing in a program: its rule now holds as written. A caller that sent `-0` sends a number inside the range.
