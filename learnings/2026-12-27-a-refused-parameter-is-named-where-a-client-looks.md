# The top of a refusal names the field, whatever refused it

When a request's values are refused, the `400` has a `refused` list. Beside the list, `path`, `rule` and `message` now always say what the first entry says, on `corvid serve` and on a built server:

```corvid
action cancel_order(id: Int) -> Int requires anyone:
    return id
```

```json
{
  "error": "invalid_input",
  "detail": "`id`: Write a whole number.",
  "path": "id",
  "rule": "Int",
  "message": "Write a whole number.",
  "parameter": "id",
  "expected": "Int",
  "found": "a string",
  "refused": [
    { "path": "id", "in": "body", "label": "Id", "message": "Write a whole number.", "found": "a string", "rule": "Int", "missing": false, "value": "two" }
  ]
}
```

Before, `path` was empty here, and it was missing when a `calc` rule of your own or a form's text was refused. A page of your own can now read `path` and `message` at the top to mark the first field, the same way for a JSON body, a form, a query and an action's input. Read the list for every refused value.

`expected`, `found`, `parameter` and `field` are older keys that are there only for some kinds of refusal; the [backend guide](../docs/guides/backend.md) says which, and when each `error` code is used.
