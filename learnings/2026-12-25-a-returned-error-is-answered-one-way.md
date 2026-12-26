# A returned error is answered one way

A route or an action declared `-> Result<T, E>` that returns `Err(...)` is answered `422`, or `409` when `E` is a `Conflict`, on `corvid serve` and on a built server. Now everything that describes the app says the same:

- the application contract gives each such route and action its `returned_error_status`;
- the OpenAPI document lists `200` with the `Ok` case and `422` or `409` with the `Err` case;
- the generated TypeScript client resolves to the `Err` instead of throwing a `CorvidError`, and the Python client returns the `Err` for that status only.

```ts
const answer = await api.lend(90);
if ("err" in answer) return answer.err;
```

One function decides the status for both servers, the contract and the clients, so they cannot drift apart.

A case of an error choice can still carry `@status(404)`. The contract and the TypeScript `Meta` table keep it for a page to read, but no server answers with it, so OpenAPI no longer lists it.

See [A route or an action that returns an error](../docs/book/12-errors.md#a-route-or-an-action-that-returns-an-error).
