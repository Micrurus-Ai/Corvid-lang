# corvid serve ends a request at its declared time limit

`corvid serve` keeps the `timeout:` a server, a route or an action declares:

```corvid
server shop:
    timeout: 30s

    route GET "/summary" -> json String:
        return summarize(notes())
```

A request that runs longer is answered at the limit, with `504` and `{"error": "request_timeout", "detail": "this request did not finish within its 30-second limit"}`. The program is stopped between two steps, even in a loop that calls nothing. An open `atomic` block rolls back, no `try` sees the stop, and the run is recorded as failed with that sentence. Time a request waits for a person's approval does not count.
