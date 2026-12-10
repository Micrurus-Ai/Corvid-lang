# 2026-12-10: routes and actions hold a calc rule

A route or an action whose input type has a calc rule can now be called. The rule is run on what arrives, wherever it is in the input:

```corvid
type Order:
    sku: String where valid_sku else "Use the format SKU-123456"

action place(order: Order) -> String requires anyone:
    return order.sku
```

A refused value is `400`, naming the field, the rule and your message:

```json
{"error": "invalid_input", "field": "Order.sku", "rule": "valid_sku",
 "message": "Use the format SKU-123456",
 "detail": "`Order.sku`: Use the format SKU-123456 (this value is \"bad\", which `valid_sku` refuses)"}
```

This holds for a route's JSON body, form and query string, and for an action called over HTTP, by a form, by an assistant, from a queue, or with `corvid act`. A browser that posts a form sees your message on the failure page.

Still to come: a calc-refined type as a tool's result, a model's reply, `T.from_json` or a table row is refused by name for now, and a native build still refuses a calc rule.
