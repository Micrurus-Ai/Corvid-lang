# A generated client reads a returned error as its `Err`

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

An action declared `-> Result<T, E>` that returns `Err(...)` has been answered `422`, or `409` when `E` is a `Conflict`, since 0.2.6. The generated TypeScript client threw that answer as a `CorvidError`. It now resolves to the `Err`, typed as the action declared it, as the action's `Ok` resolves. The same holds for a route declared `-> json Result<T, E>`, which is now answered the same way.

```corvid
action lend(days: Int) -> Result<Int, String> requires anyone:
    if days > 30:
        return Err("a loan is 30 days at most")
    return Ok(days)
```

| Call | Before | Now |
| --- | --- | --- |
| `api.lend(10)` | resolves to `{tag: "ok", ok: 10}` | the same |
| `api.lend(90)` | throws a `CorvidError` with `status` `422` and `body` `{tag: "err", err: "a loan is 30 days at most"}` | resolves to `{tag: "err", err: "a loan is 30 days at most"}` |
| a call whose input does not fit, or by a caller who may not | throws a `CorvidError` (`400`, `403`) | the same |

The generated Python client already returned an `Err` for such an answer. It now does so only for the status the contract gives the call's returned error, so another refusal whose body happens to hold an `err` field is raised as a `CorvidHTTPError`.

The OpenAPI document lists the status too: `200` with the `Ok` case and `422` or `409` with the `Err` case, for each route and action that can return an error. It used to list `200` with the whole `Result`, and, for an error choice whose cases carry `@status(code)`, one response per code. No server answers with a case's `@status`, so those responses are no longer listed. The application contract gives each such route and action a `returned_error_status`.

## Why

The client's type said the call returns a `Result`, and the caller wrote the `match` for it, but the `Err` case never arrived: it was thrown. The OpenAPI document listed statuses no server sends and left out the ones it does.

## Who is affected

A TypeScript program that catches a `CorvidError` to learn that an action returned an error. That `catch` no longer runs for it; the call resolves to the `Err` instead.

A program generated from the OpenAPI document by another tool, which now sees `422` or `409` for a returned error and no longer sees a case's `@status` code.

## What to do

Write the generated client again (`corvid contract ts-client`, `corvid generate sdk --language python`), build `@corvid-lang/client` again from this release (the generated TypeScript passes it the status), and read the `Err` from the answer:

```ts
const answer = await api.lend(90);
if ("err" in answer) return answer.err;
```

A `catch` for a `CorvidError` stays right for every other refusal. See [A route or an action that returns an error](../book/12-errors.md#a-route-or-an-action-that-returns-an-error).
