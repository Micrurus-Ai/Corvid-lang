# A built program runs your calc rules

A field refined by a calc of your own holds in a built program as it does under `corvid run`:

```corvid
calc valid_sku(sku: String) -> Bool:
    return sku.starts_with("SKU-") and sku.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    quantity: Int
```

`Order(sku, 2)`, `Order { sku: sku, quantity: 2 }`, `Order { sku: sku, ..order }` and `order.sku = sku` each run `valid_sku`, and a value it refuses stops the program with the same sentence on both:

```
corvid: runtime error: `Order.sku`: Use the format SKU-123456 (this value is "x", which `valid_sku` refuses)
```

A rule has 1,000,000 rounds and 16 nested calls: a round is one function body entered (a calc, a lambda) or one pass of a loop. A rule that needs more stops with `` the rule `valid_sku` did not finish for this value ``, at the same value on both.

Not yet: a built program that decodes a type with a calc rule (an argument from outside, a tool's or a model's answer, a table row, `json.decode`) is refused for native code, naming the field and the rule; it runs on the interpreter. Decoding with the rule in native code is next.
