# 2026-12-09: a built server streams

A route whose handler returns `Stream<T>` now runs in the server `corvid build --target=server` produces. It answers with the Server-Sent Events `corvid serve` sends, a `chunk` per item as it is made, then `completed`:

```corvid
agent ticker() -> Stream<Tick>:
    yield Tick(1, "first")
    yield Tick(2, "second")

server shop:
    route GET "/ticks" -> json Stream<Tick>:
        return ticker()
```

```sh
curl -N 127.0.0.1:8080/ticks
# event: chunk
# data: {"n":1,"label":"first"}
# ...
# event: completed
# data: null
```

A stream that fails partway ends with `failed` and `{"error": "handler_failed", ...}`. A client that disconnects stops the work.

For now, the build refuses a stream route that can stop on an `@budget`, a prompt's token limit or confidence floor, or a `try ... timeout`, naming the route and the reason. `corvid serve` runs those routes, and the built server will answer those stops with serve's own codes next.
