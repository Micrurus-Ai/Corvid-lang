# An error case is answered with its status

A case of an error type can name the status a route or an action that returns it is answered with:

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

`Err(NotFound)` is answered `404`, `Err(CatalogueDown)` `503`, and `Err(Banned)` `422`, on `corvid serve` and on a built server alike. The body is the same `{"tag": "err", "err": ...}` for each.

- OpenAPI lists each status, with the error's body.
- The board, the activity panel and an action's form show the action's error words for every case, whatever status it names.
- The TypeScript and Python clients read each as the typed `Err`, and tell the cases apart by the body.
- A case may name a status from `400` to `599`, other than `401` and `407` (`E0749`).
- A case can't set a header yet, so a `429` or `503` is sent without `Retry-After`.
- A request refused before the action ran is answered as before, and a `Conflict` is `409`.
