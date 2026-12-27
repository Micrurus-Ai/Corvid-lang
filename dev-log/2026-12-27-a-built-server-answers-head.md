# A built server answers HEAD on a GET route (readiness 404)

**What changed.** A built server now answers `HEAD` on a `GET` route as `corvid serve` does: the handler runs, and the answer comes back with the `GET`'s status and headers and no body. Before, it refused every `HEAD` with `405`, though its own `allow` header listed `HEAD`. A server with no routes takes `HEAD` as it takes `GET`.

**Why this way.** `corvid serve` routes with axum, whose `GET` route answers `HEAD` by running the handler; the body is dropped on the way out. The built server matches the method itself, so it now lets `HEAD` match a declared `GET`. The answer's body is dropped by the same HTTP layer. A path with no `GET` route still refuses `HEAD` with `405`, and its `allow` header is unchanged.

**Found by** Desktop's architecture review, by reading the code. Confirmed by the new test, which failed before the change: the built server answered `405` with `allow: GET,HEAD`.

**Tested.**
- New `a_built_server_answers_head` (one test, run against both servers): passes, and fails with the change removed.
- Still pass: `a_run_receipt_is_given_alike_on_both_servers`, `a_built_server_keeps_python_warm`, and the driver's `server_render` unit test.

**Not tested.** The whole of the command line's suite; CI runs it. No answer under `corvid serve` changes.
