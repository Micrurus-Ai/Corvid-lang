# A path reaches only the route it names

A route answers a path only as the route declares it, on `corvid serve` and on a built server alike.

```corvid
server store:
    route POST "/order" form Order -> json Sale:
        return Sale.add(body.quantity)

    route GET "/sales/{id: Int}" -> json Int:
        return match Sale.get(path.id):
            Some(sale) -> sale.quantity
            None -> 0

    route GET "/sales/latest" -> json Int:
        return 0
```

What to know:

- **A trailing slash is another path.** `/order/`, `/order//` and `//order` are not `/order`; each is answered `404` with `{"error":"not_found","detail":"no route answers this path"}`. To answer one, declare it as its own route.
- **A parameter takes one segment that is not empty.** `/sales/1` reaches `/sales/{id: Int}`; `/sales/`, `/sales/1/` and `/sales//1` reach no route.
- **A parameter's `%XX` escapes are decoded once.** `/echo/a%2Fb` gives `path.word` the value `a/b`, and `/echo/50%25` gives `50%`. A `%` not followed by two hexadecimal digits is kept. A segment that is not text once decoded (`%FF`) reaches no route.
- **A written segment wins over a parameter.** `/sales/latest` is answered by its own route, not by `/sales/{id: Int}`, whichever is declared first.
- **The query string is not part of the path.** `/order?from=list` reaches `/order`.

A built server once took a trailing slash, a doubled slash, and the first-declared of two routes that both took a path; it now decides by the same code as `corvid serve` (`corvid_runtime::route_path`). See [the release note](../docs/releases/next-a-path-reaches-only-the-route-it-names.md).
