# A refusal's own keys describe the first value in its `refused` list

When a request's values are refused, the `400` answer lists every refused value in `refused`, in the order it was read, and its other keys describe the first of them. That now holds when a `calc` rule of your own refused the first value and the value's type refused a later one. The answer then has `detail`, `field`, `rule` and `message` for the rule's refusal, exactly as when it is the only refusal, and no `path`, `expected` or `found` outside the list.

```json
{
  "error": "invalid_body",
  "detail": "`Order.sku`: Use the format SKU-123456 (this value is \"nope\", which `valid_sku` refuses)",
  "field": "Order.sku",
  "rule": "valid_sku",
  "message": "Use the format SKU-123456",
  "refused": [
    { "path": "sku", "message": "Use the format SKU-123456", "found": "\"nope\"", "rule": "valid_sku" },
    { "path": "pairs", "message": "must be Int", "found": "a string", "rule": "Int" }
  ]
}
```

Before, `detail`, `path`, `expected` and `found` described `pairs`, the second entry. It is the same for a route's JSON body, form and query and an action's input, on `corvid serve` and on a built server. An answer whose first refused value was refused by its type is unchanged.
