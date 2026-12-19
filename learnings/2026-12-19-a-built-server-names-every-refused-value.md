# A built server names every refused value

A request can have several bad values. Some are not of their type, and some break a calc rule (`sku: String where valid_sku`). A server built with `corvid build --target server` now names them all in one answer, in the order they were sent, as `corvid serve` does:

```json
{"error": "invalid_body", "refused": [{"path": "sku", ...}, {"path": "pairs", ...}]}
```

This holds for a route's body, query and form, and for an action's input.
