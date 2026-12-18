# A built server holds a request to your calc rules

A server built with `corvid build --target=server` now runs a field's calc rule on what a request sends, as `corvid serve` does:

```corvid
calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

type Order:
    sku: String where valid_sku else "Use the format SKU-123456"
    pairs: Int

server shop:
    route POST "/order" body Order -> json String:
        return body.sku

action place(order: Order) -> String requires anyone:
    return order.sku
```

A route's body, form and query, and an action's input, are held to every rule inside them, however deep (a list of orders, a variant's payload). A refused value gets the same `400` from both servers: `detail`, `field`, `rule`, your `message`, and every refused value in `refused` with its place (`orders[1].sku`).

A rule that does not finish is the server's failure on a route, `500` with `"error": "rule_not_checked"`, on both servers.

Not yet in a built program: a calc rule on a value decoded elsewhere (`json.decode`, a tool's or a model's answer, a table row, a job's argument). Such a program is refused for native code by the field and the rule's name; it runs on the interpreter.
