# A case names only a status an error can be answered with

`@status(code)` on a case of an error type must name a status from `400` to `599`, other than `401` and `407`:

```corvid
public type LendError:
    @status(404)
    | NotFound
    @status(503)
    | CatalogueDown
    | Banned
```

Any other status is the error `E0749`:

- **Below `400`:** a returned error is a request that ran and was refused, so it is never answered as a success or a redirect.
- **`401` and `407`:** they need a challenge header the program does not write. Signing in is answered by the server's own `identity` handling.
- **Above `599`:** not an HTTP status.

A `5xx` is allowed, for an error that means a service the action depends on is down.

Both servers answer a returned error of the case with its status. A case with no status is answered `422`, or `409` for a `Conflict`. The application contract, OpenAPI and the generated clients list each status.
