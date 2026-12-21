# A route that returns an error answers its status

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A route declared `-> json Result<T, E>` that returns `Err(...)` is now answered `422`, or `409` when `E` is a `Conflict`. It was answered `200`. This holds on `corvid serve` and on a built server, by the rule an action's returned error has been answered with since 0.2.6: one function decides both.

```corvid
traces: none

server board:
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        if path.amount > 10:
            return Err("too much")
        return Ok(path.amount)
```

| Request | Status before | Status now | Body |
| --- | --- | --- | --- |
| `GET /spend/5` | `200` | `200` | `{"tag":"ok","ok":5}`, unchanged |
| `GET /spend/50` | `200` | `422` | `{"tag":"err","err":"too much"}`, unchanged |
| an `Err(Taken(...))` from a route declared `-> json Result<Move, Conflict<Move>>` | `200` | `409` | the conflict, unchanged |

The body is the value the route returned, as before, and is the body an action answers for the same error. A route that cannot return an error, and a route that answers `html`, are answered as before.

A browser that asks for the route's answer as a page (it sends `Accept: text/html`) is shown a page with the error's own words and the same status, as it is shown for any failure a route answers with JSON. Before, it was sent the JSON with `200`.

## Why

A program that read the status saw success for a route that had refused, so `fetch`'s `response.ok`, a retry rule and a monitor all counted a failure as a success. An action has said so in its status since 0.2.6; a route that returns the same `Result` now does too.

## Who is affected

A program that calls a route declared `-> json Result<T, E>` and treats any status other than `200` as a failure without reading the body. Such a program now sees the failure the body always described. A program that reads the body's `tag` keeps working unchanged.

The generated TypeScript client throws a `CorvidError` for a status other than `2xx`. A call to such a route that returns `Err` now throws one carrying the status and the same body (`error.body.tag === "err"`), as a call to an action already did. Reading a returned error as the typed `Err` again is open work on the readiness list.

## What to do

If your caller reads the body to tell `Ok` from `Err`, nothing. If it checks the status, a `422` or `409` from such a route is the route's own error, and its body is the `Err` the route returned. If a route answers an error that is not a refusal and you want `200`, return it as part of `Ok` (for example `Ok(Outcome)` with the outcome as a choice).
