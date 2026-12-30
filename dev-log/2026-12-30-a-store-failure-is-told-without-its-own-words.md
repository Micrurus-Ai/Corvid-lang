# A store failure is told without its own words

Readiness 973, found beside another fix. When a store of Corvid's own failed, some answers carried the store's error text to the caller. That text names tables and columns and quotes the statement: "no such column: tenant_id in select id, actor_id, tenant_id, ...". It helps an operator, who did not get it, and tells a stranger about the inside of the server.

## Which answers

All on both servers, which share the code:

- a call with an `Idempotency-Key`, `500 store_failed`;
- `GET /__delegations` and `DELETE /__delegations/<id>`, `500 store_failed`;
- `POST /__delegations`, `400 invalid_grant`, when the grant could not be written.

## What changed

- The answers keep their status and code, and say one fixed sentence that sends the operator to the log.
- The cause goes to the server's log, in one line with the route, with secrets replaced as in every other such line. `corvid serve` uses the line it already writes for a handler's failure.
- `Done.store_failures`, which the grant routes already handed both servers, now carries these failures too. The log called each one "the activity store failed", which was wrong for the store of grants.
- A grant that names an action twice is the person's mistake. It was told through the same path as a store failure, so it is now checked before the store is asked, by the store's own rule (`auth::named_twice`). Its answer is the same as before.

When a grant is revoked and the calls waiting under it cannot be ended, the answer now says that the grant is revoked. Before, it read as if nothing had happened.

## Left as it is

`POST /__delegations` answers `400` when the store fails, where the other two answer `500`. Changing a status is a change of meaning, so it is filed and not changed here.

## Tested

On Linux: one program under `corvid serve` and as a built server, with a table of each store replaced by one the server does not know. The test compares all four answers with the fixed sentences and finds each cause in the log. On the code before the change both servers failed it, each answering the database's text. The tests of grants and of retried calls on both servers pass, and the workspace compiles.

## Not tested

Windows and macOS here; CI runs them. A grant revoked while the calls waiting under it cannot be ended: that sentence was not seen from a running server.
