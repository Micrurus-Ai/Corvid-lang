# A refused entry says which part of the request its value was sent in

Every entry of a refusal's `refused` list has a new key, `in`. Its value is `query` or `body`: the part of the request the refused value was sent in.

A route can read a query and a body in one request, and both can have a field of the same name. Before, an entry with `"path": "limit"` did not say which `limit` was refused. Now it does:

```json
{
  "error": "invalid_query",
  "detail": "query param `limit`: `many` is not a whole number",
  "refused": [
    { "path": "limit", "in": "query", "message": "`many` is not a whole number", "found": "many", "rule": "Int" }
  ]
}
```

- A form is a body, so a form's entries say `"in": "body"`.
- An action's input is a body, whether it was sent as JSON or as a form.
- The words are the ones OpenAPI uses for the same thing. A value in the route's own path is refused without a list today (`invalid_path_param`); when it has one, its entry will say `path`.

It is the same on `corvid serve` and on a built server. The published OpenAPI schema for a refusal lists `in` among an entry's keys.

Nothing was removed or renamed: `path`, `message`, `found` and `rule` are as they were, and so are the keys beside the list. A program that compares a whole entry for equality, key for key, will see the new key.

The [backend guide](../docs/guides/backend.md) has the table of an entry's keys.
