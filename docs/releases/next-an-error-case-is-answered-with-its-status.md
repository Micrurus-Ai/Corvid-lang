# An error case is answered with its status

This page is the record the next release's notes copy under "what changes in a correct program". It is not a release's notes by itself.

## What changes

A case of an error type written with `@status(code)` is now answered with that status, on `corvid serve` and on a built server alike:

```corvid
public type LendError:
    @status(404)
    | NotFound
    @status(503)
    | CatalogueDown
    | Banned

public action lend(book: String) -> Result<Loan, LendError>:
    ...
```

`Err(NotFound)` is answered `404` and `Err(CatalogueDown)` `503`. `Err(Banned)`, which names no status, is answered `422`, as every returned error was before. The body is unchanged: `{"tag": "err", "err": ...}`.

Before this release both servers answered every returned error `422`, or `409` for a `Conflict`, and the warning `W0703` said so where `@status` was written. `W0703` is retired.

The application contract lists each case's status (`returned_error_status_by_case`), OpenAPI lists each status with the error's body, and regenerated TypeScript and Python clients read each one as the typed `Err`.

## What to check

- **A caller that goes by the status.** A page's `fetch`, a retry rule or a monitor that took every returned error as `422` now sees the case's status. A retry rule that retries `5xx` retries a case marked `503`.
- **A generated client.** Regenerate it (`corvid contract ts-client`, the Python client), so it reads every status as the typed `Err`. A client generated before this release reads only `422` that way, and a case's own status comes to it as a refusal.
- **To keep `422` for a case**, remove its `@status`.

## What did not change

A request refused before the action ran, because its input broke a rule or did not parse, is answered as before. A `Conflict` is answered `409`. A case can't set a header yet, so a `429` or `503` is sent without `Retry-After`.
