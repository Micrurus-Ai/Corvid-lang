# 2026-12-09: a built server takes JSON and forms

The server `corvid build --target=server` produces now runs `POST`, `PUT`, `PATCH` and `DELETE` routes, reading a `body` as JSON and a `form` as a urlencoded form, with the answers `corvid serve` gives:

```corvid
server shop:
    route POST "/orders" body NewOrder -> json Created:
        return create(body)

    route PUT "/orders/{id: Int}/form" form OrderForm -> json Created:
        return update(path.id, body)
```

```sh
curl -X POST 127.0.0.1:8080/orders -d '{"item":"tea","quantity":11,"tags":[]}'
# 400 {"error":"invalid_body","detail":"at `quantity`: expected a value between(1, 10), found 11", ...}
```

Both servers read bodies up to 2 MiB.

A list field's length refinement is now enforced on JSON everywhere, including route bodies and `T.from_json`. For example, `tags: List<String> where len_between(1, 2)` refuses `[]`. Before this, only the interpreter's own conversion checked it. OpenAPI now states the bound as `minItems` and `maxItems`.
