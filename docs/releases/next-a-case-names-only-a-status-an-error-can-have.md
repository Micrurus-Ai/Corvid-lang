# A case names only a status an error can be answered with

This page is the record the next release's notes copy under "what to change". It is not a release's notes by itself.

## What to change

A case of an error type written with `@status(code)` must now name a status from `400` to `599`, other than `401` and `407`. Any other status is the error `E0749`, where it was the warning `W0703` before:

```corvid
public type LendError:
    @status(302)
    | NotFound
```

> `LendError.NotFound` is answered with `302`, which a returned error cannot be: a returned error is a request that ran and was refused, so it is never answered as a success or a redirect

- **A `1xx`, `2xx` or `3xx`** would tell every caller that goes by the status that the request succeeded or moved.
- **`401` and `407`** need a challenge header the program does not write. Signing in is answered by the server's own `identity` handling.
- **A `5xx`** is allowed. An error can mean a service the action depends on is down.

What to do: name a status in the range, such as `@status(404)` for "not found", or remove `@status`, and the case is answered `422`.

## What did not change

No server answered with `@status` before this change, and none does yet, so no answer changes. A status in the range is still warned about with `W0703`. The application contract writes nothing new for a program that compiles.
