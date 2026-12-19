# A refused entry says when nothing was sent there

Every entry of a refusal's `refused` list has a new key, `missing`. It is `true` when nothing was sent there, a required field left out, and `false` for a value that was sent and refused.

A form posted with `quantity=12` to a route whose record also needs `item`:

```json
{
  "error": "invalid_form",
  "detail": "missing form param `item`",
  "refused": [
    { "path": "item", "in": "body", "message": "is required", "found": "nothing", "rule": "String", "missing": true },
    { "path": "quantity", "in": "body", "message": "`12` is not a number between 1 and 10", "found": "12", "rule": "between(1, 10)", "missing": false }
  ]
}
```

Before, the only way to tell the two apart was to compare `found` with the word `nothing` or `message` with `is required`. Those are words for a person and may be reworded; `missing` is the key to read. Text that happens to read `nothing` is a value that was sent, so its entry says `false`.

The key is always present. It is the same for a JSON body, a form, a query and an action's input, on `corvid serve` and on a built server, and the published OpenAPI schema of a refusal lists it among an entry's keys as a boolean.

Nothing was removed or renamed. A program that compares a whole entry for equality, key for key, will see the new key.
