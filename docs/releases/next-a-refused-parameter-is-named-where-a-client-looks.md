# A refused parameter is named where a client looks

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What changed

A request whose values are refused is answered `400` with a `refused` list and, beside it, keys that describe the list's first entry. Two of those keys were wrong for an action that takes several inputs, and which keys were there depended on what refused the value. Now `path`, `rule` and `message` are always beside the list, each with the value the first entry has, on `corvid serve` and on a built server.

```corvid
type Line:
    quantity: Int

action cancel_order(id: Int) -> Int requires anyone:
    return id

action move_order(id: Int, line: Line, note: String) -> Int requires anyone:
    return id
```

### A value that had another value before

| Sent | Key | Before | Now |
| --- | --- | --- | --- |
| `{"id":"two"}` to `cancel_order` | `path` | `""` | `"id"` |
| `{}` to `cancel_order` | `path` | `""` | `"id"` |
| `{"id":1,"line":{"quantity":"x"},"note":"n"}` to `move_order` | `path` | `"quantity"` | `"line.quantity"` |

In each row the first entry of `refused` already said the new value, and `parameter` (`id`, `line`) is unchanged. The guide says the keys beside the list describe its first entry; the old values did not.

### Keys that were not there before

| The first value was refused by | Before | Added |
| --- | --- | --- |
| its type or a built-in rule, in JSON | `path`, `expected`, `found`, and `parameter` in an action with several inputs | `rule`, `message` |
| a `calc` rule of the program's own with `else "..."` | `field`, `rule`, `message` | `path` |
| a `calc` rule of the program's own with no `else` | `field`, `rule` | `path`, and `message`: `This value is not accepted.` |
| a form's or a query's text, by its type or a built-in rule | none | `path`, `rule`, `message` |

### What did not change

The `error` code, `detail`, every entry of `refused`, and the older keys `expected`, `found`, `parameter` and `field`, which are written when they were before and hold what they held. A refusal of the whole request (an input that is not an object, a value in a route's path) still has `error` and `detail` alone.

The OpenAPI document's schema for a refused input now describes every one of these keys. Before, it described the keys of a built-in rule's refusal only and allowed no others, so a `calc` rule's `field`, `rule` and `message` were sent and not described.

## Who is affected

- A caller that reads the top-level `path` of a refused action input with several parameters and expects the place inside the parameter (`""`, `quantity`).
- A caller that tells which kind of rule refused a value by whether `rule`, `message` or `path` is present beside the list. Read `field` (a rule of the program's own) or `expected` (a type or a built-in rule) for that, or the entry's `rule`.
- A caller that validates a `400` against the old OpenAPI schema, which allowed fewer keys.

## What to do

Read `path`, `rule` and `message` beside the list, or the entries of `refused`. If a program joined `parameter` and `path` to find the place, read `path` alone.
