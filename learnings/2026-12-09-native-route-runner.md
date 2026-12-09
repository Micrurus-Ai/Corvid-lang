# 2026-12-09: a built server runs your routes

`corvid build --target=server` now builds a server that runs the program's routes as native code, with the answers `corvid serve` gives:

```corvid
server shop:
    route GET "/orders/{id: Int}" query OrderQuery -> json OrderView:
        return OrderView(path.id, status_of(query.status), query.tag)

    route GET "/" -> html:
        return "<h1>Shop</h1>"
```

```sh
corvid build src/shop.cor --target=server
CORVID_PORT=8080 target/server/shop_server
curl '127.0.0.1:8080/orders/7?status=late&tag=a&tag=b'   # {"id":7,"status":"late","tags":["a","b"]}
curl 127.0.0.1:8080/orders/seven                          # 400 {"error":"invalid_path_param","detail":"id: `seven` is not an Int"}
```

Before this, the built server ignored the routes and ran the entry agent for every path.

For now a built server runs `GET` routes. The build names every other route and why, such as `route POST /notes: only GET routes run in a built server yet`, and `corvid serve` still runs it. Request bodies, traces and streamed routes come next.

`corvid serve` also now answers an unknown path with `404 {"error":"not_found","detail":"no route answers this path"}`, and a method a route does not declare with `405 {"error":"method_not_allowed",...}`. Both used to answer with an empty body.
