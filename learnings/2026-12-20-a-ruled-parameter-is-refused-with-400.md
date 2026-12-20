# A rule on an action's own parameter answers `400`, not `500`

An action can put a rule on its own parameter:

```corvid
action tip(copies: Int where between(1, 9), note: String) -> String requires anyone:
    return note + " x" + copies.to_string()
```

A call that breaks the rule never reached the action, but until now `corvid serve` answered it `500 handler_failed`, as if the server had failed. It now answers `400`, as it does for a rule on a field of a record the action takes, with the same entry in `refused`.

`POST /actions/tip` with `{"copies": 30, "note": "x"}`:

```json
{
  "error": "invalid_input",
  "detail": "parameter `copies`: expected a number between 1 and 9, found 30",
  "parameter": "copies",
  "path": "",
  "expected": "a number between 1 and 9",
  "found": "30",
  "refused": [
    {"path": "copies", "in": "body", "label": "Copies", "rule": "between(1, 9)",
     "message": "must be a number between 1 and 9", "found": "30", "value": 30, "missing": false}
  ]
}
```

The same call as a form (`copies=30&note=x`) answers `400 invalid_form` with ``form param `copies`: `30` is not a number between 1 and 9``, and a browser gets its form back holding what was typed, with that sentence beside the field. Every refused parameter is listed at once.

This holds for `between` on an `Int` and on a `Decimal`, `len_between` on text and on a list, and `not_blank`.

The other ways of calling an action read its input through the same code, so they changed with it:

- `corvid act tip --copies 30 --note x` prints ``error: `--copies` `30` is not a number between 1 and 9`` and exits 1. Before, it printed the failure of the call with a position in the source.
- An assistant's `tools/call` is answered a tool error whose `structuredContent` is the body above, so it can correct the value. Before, it was told the request handler failed.

**If your client treated `500` from an action as "try again"**, a value outside a parameter's rule is now `400`, which says the request itself must change.

A program that calls the action from Corvid code is checked where the call starts, as before.

A built server (`corvid build --target=server`) answers the same way.
