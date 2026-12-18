# Every value a rule refuses is listed, where it was sent

2026-12-17

A value refused by a rule of your own now comes back in the same shape as any other refused value:

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

calc even(n: Int) -> Bool:
    return n % 2 == 0

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    pairs: Int where even
```

Sending `{"sku": "bad", "pairs": 3}` is answered `400` with:

```json
"refused": [
  { "path": "sku", "message": "Use the format SKU-123456", "found": "\"bad\"", "rule": "valid_sku" },
  { "path": "pairs", "message": "must satisfy `even`", "found": "3", "rule": "even" }
]
```

- Every refused value is listed, not only the first.
- `path` is where the value was sent (`sku`, `orders[1].sku`, `order.pairs`), not the type that declares it (`Order.sku`).
- `field`, `rule` and `message` are still there, about the first, so a program that read them reads the same.
- A form a person posted comes back with both fields marked and "Place: two things to fix".
