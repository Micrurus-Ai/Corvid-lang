# A route that returns an error answers its status

A route declared `-> json Result<T, E>` that returns `Err(...)` is now answered `422`, or `409` when `E` is a `Conflict`, on `corvid serve` and on a built server. It was answered `200`.

```corvid
traces: none

server board:
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        if path.amount > 10:
            return Err("too much")
        return Ok(path.amount)
```

`GET /spend/5` is `200 {"tag":"ok","ok":5}` and `GET /spend/50` is `422 {"tag":"err","err":"too much"}`. The body is unchanged, and is the body an action answers for the same error: an action and a route that return the same `Result` are answered by one rule. A browser that asks for the answer as a page is shown the error's words with the same status.

A caller that reads the body's `tag` keeps working. A caller that went by the status alone now sees the failure. The generated TypeScript client throws a `CorvidError` carrying the status and the body for such an answer, as it does for an action's.
