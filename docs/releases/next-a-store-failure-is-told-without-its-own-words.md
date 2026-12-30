# A store failure is told without its own words

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**An answer no longer carries the error text of one of Corvid's own stores.** When the store of kept answers or of grants failed, the caller was sent the database's own message, which names tables and columns and quotes the statement. It holds no stored value, but it is not a caller's to read. This affected `corvid serve` and built servers.

| Request | Status and code, unchanged | `detail` now |
| --- | --- | --- |
| a call with an `Idempotency-Key` | `500 store_failed` | "the store that keeps answers for retried calls failed, so this call was not run; the server log has the details" |
| `GET /__delegations`, `DELETE /__delegations/<id>` | `500 store_failed` | "the store that keeps grants failed; the server log has the details" |
| `DELETE /__delegations/<id>`, when the grant was revoked and the calls waiting under it could not be ended | `500 store_failed` | "the grant is revoked, but the calls waiting under it could not be ended; the server log has the details" |
| `POST /__delegations` | `400 invalid_grant` | "the grant could not be kept; the server log has the details" |

The cause is in the server's log, with the route it belongs to.

**What to do:** nothing, unless a client reads the database's message in `detail`. Read `error` instead.
