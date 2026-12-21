# A route that returns an error answers its status

Status: **built, waiting for the owner's approval in writing before it merges.** It changes what a correct program is answered (see [what may change](../stability.md), "Meaning" and "What a server answers"). Readiness item 250, issue #1122. It finishes what [an action that fails says so in its status](an-action-that-fails-says-so-in-its-status.md) began: the owner approved that change for actions on 2026-12-16.

## What is wrong today

A route declared `-> json Result<T, E>` that returns `Err(...)` is answered `200` with the error as its body, on both servers:

```corvid
traces: none

server board:
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        if path.amount > 10:
            return Err("too much")
        return Ok(path.amount)
```

`GET /spend/50` is `200 {"tag":"err","err":"too much"}`. The same `Result` returned by an action is `422`. A program reading the status sees success, and one language answers one value two ways.

## The change

A route's returned error is answered by the action's rule, `corvid_runtime::action_status::of_returned_error`: `422`, or `409` when `E` is a `Conflict`. The body is unchanged, and is the body an action answers for the same error. A route that cannot return an error, a page route and a stream are answered as before.

- **`corvid serve`** decides the status in one place, `serve_cmd/reply.rs::finish`, which answers routes and actions alike. The action's own copy of the decision is removed.
- **A built server**: the code generator already reads every handler's status by that function; it now passes it to `corvid_route_answered` as it passes it to `corvid_action_answered`. The runner says the status on the line the server already reads for an action (`corvid-returned-error: 422`).
- **A browser** that asks for such an answer as a page is shown the error's own words (`browser_answers::failure_page`, shared by both servers), where a `422` page would otherwise say only "Unprocessable Entity".
- **An approval**: a route's held request that returns an error is recorded as a returned error by a built server too, as `corvid serve` already recorded it.

## Alternatives

1. **Leave routes at `200`.** A route is a lower-level surface than an action, so it could be argued its author picks the status. But the author cannot: a `json` route has no way to set one. And one `Result` answered two ways is the inconsistency the rules forbid.
2. **A `return status 422 <value>` form for `json` routes**, as page routes have. It adds a second way to say what the declared type already says. It may still come for statuses other than a returned error.
3. **Honour a variant's `@status(code)`**, which the contract and OpenAPI already advertise for an error choice. Neither server answers it today, before or after this change. Filed as item 265, with the generated clients and OpenAPI, so the three agree in one change.

## Three tiers

The backend decides the status once, from the declared type. The interface gets a status a browser's `fetch` and a page read alike, and a page with the error's words. An assistant calling a route reads the refusal from the status as it does for an action.

## What it alters in this repository

The tests that call a route declared `-> json Result<T, E>` (`serve_smoke`'s SQLite service, HTTP relay and access log tests; the notes example in `examples_gallery`) were run against the change. One held the old status: `served_outbound_http_obeys_deadlines_and_client_cancellation` expected `200` from the relay's `/wait` route when an upstream redirect is refused and the route returns `Err`; it now expects `422`. The rest pass unchanged. The TypeScript client's route test returns an `Ok`. The generated TypeScript client now throws a `CorvidError` for such a route's `Err`, as it does for an action's; reading it as the typed `Err` again is item 265.
