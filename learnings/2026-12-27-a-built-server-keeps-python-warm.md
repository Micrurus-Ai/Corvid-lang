# A built server keeps Python warm

A server built with `corvid build --target=server` from a program that imports Python starts Python once, when the server starts, and keeps it for every request, as `corvid serve` does. A request that calls Python no longer pays to start Python and import its modules.

What a module holds lasts between requests, on both servers:

```python
# python/counter.py
count = 0


def next():
    global count
    count += 1
    return count
```

```corvid
effect counts_calls:
    cost: $0.0001

import python "./python/counter" as counter effects: counts_calls:
    fn next() -> Int

traces: none

server counting:
    route GET "/next" -> json Int:
        return counter.next()
```

Three requests to `GET /next` answer `1`, `2` and `3` under `corvid serve` and on the built server.

- Python calls take turns, one at a time, on both servers.
- If the server's Python stops, the server says so on its error stream and starts it once more; what modules held starts fresh. A call that was running when it stopped answers that Python is not available, and is never run twice.
- A server whose program imports no Python starts nothing extra and needs no Python installed.
- A durable run, started by asking an action with `Prefer: respond-async`, shares the routes' Python on both servers. A worker started with `corvid jobs run` has its own Python, on both engines, so a module's state there is apart from the server's.
