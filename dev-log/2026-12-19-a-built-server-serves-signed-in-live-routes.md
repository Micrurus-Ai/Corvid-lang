# A built server serves a signed-in live route

Issue #957, slice 2 of [live routes in a built server](../docs/proposals/live-routes-in-a-built-server.md), on #1016.

Slice 1 served a `live` route that lets anyone watch. A `live` route with a `requires` that needs a signed-in caller was refused at build. Now a built server serves it as `corvid serve` does.

## How it works

- **Authorization.** When a page subscribes to a signed-in live route, the server starts a route runner on the entry with `CORVID_LIVE` and the socket's cookie on standard input. The runner checks the caller against the declaration's `requires` with `authorize`, the check every built route makes. It prints the caller as the handler's `actor` record, with the key the subscription shares an evaluation under. A refusal ends the run with the usual exit status: 403 becomes a `forbidden` frame, and 401 closes the socket with 1008.
- **Evaluations.** An evaluation runs as the caller its authorization verified. The server passes that caller in the question, and the runner reads no credentials for it. A shared evaluation can outlive the subscriber who started it, so it must not depend on that subscriber's session.
- **Sharing.** The key names the caller only when the query reads `actor`. That rule (`reads_actor`) moved from `corvid serve` into `corvid_ir`, so both servers decide sharing the same way.
- **Session changes.** Slice 1 already reopened every subscription when the session changed. Reopening now authorizes again, as `corvid serve` does.

## Decisions

- **Checked on subscribe and on session change, not on every evaluation.** The proposal said "on every evaluation". `corvid serve` checks on subscribe and when the session changes, and a shared evaluation has no one caller to check. So the built server follows serve, and the proposal now says so.
- **The authorization is a separate runner question, not part of the first evaluation.** A subscriber who joins a running evaluation must still be checked, and it starts no evaluation.
- **A query that lets anyone watch and takes `actor` stays refused at build.** The checker already rejects every way such a query could use `actor`, so the refusal cannot be reached from source today. It stays as a guard, because `corvid serve` hands that `actor` a placeholder caller, and a built server would have to choose one.

## Tested

- `built_server_live` runs one program on `corvid serve` and on a built server and compares every frame byte for byte, now including:
  - a signed-in route;
  - a permission the caller lacks;
  - a query that reads `actor`, for two callers who each see only their own rows;
  - a session that ends, which closes the socket with 1008 on both.
- `native_routes::a_built_server_refuses_the_live_routes_it_cannot_serve_yet` now expects the signed-in route to build.
- New unit test for the sharing key in `live_runner_exports`.
- `cargo check --workspace --all-targets`; `corvid-ir` and serve's live unit tests; the corpus gate (exit 1, the deliberate fixture).

## Not tested

- A session whose roles change while a socket is open. Re-authorization on "changed" runs the same path as subscribing, but no test changes roles mid-socket on either server.
- On Postgres, live sharing across processes.
