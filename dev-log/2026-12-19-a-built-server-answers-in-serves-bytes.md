# A built server answers in `corvid serve`'s bytes

Issue #1030, found by a tester on 0.2.6-beta.2.

A built server and `corvid serve` gave the same answers as values, but not the same bytes:
- `GET /healthz`: the built server answered `{"status":"ok"}` as JSON; serve answers an empty 200.
- `GET /readyz`: the built server answered `{"ready":true}`; serve answers an empty 200 when ready.
- Every failure the built server writes itself (404, 405, 413, 429, 504 and the rest) put `error` before `detail`. Serve's `PublicFailure::body` comes out `detail` first, because serde_json writes object keys in sorted order.

`native_routes` compared JSON bodies as values, so the order never showed. A client that reads the body as text, or compares hashes, would have seen two servers.

## The fix

- `failure_body` writes serve's order, and `error_response` now calls it. Before, it had its own copy of the format.
- `/healthz` and `/readyz` answer an empty 200 with no content type, as serve does. `complete` leaves the type off an empty answer (axum would otherwise label it `text/plain`).
- `native_routes`' `same_body` compares bytes, everywhere it is used. Its first test now also asks `/healthz` and `/readyz`.

## Decisions

- **Serve's bytes are the contract.** Nothing under `corvid serve` may change in this work, and a body made by serde_json is what every other serve answer looks like.
- **Filed, not fixed here:**
  - The built server's `/readyz` checks nothing, where serve checks its stores.
  - The built server alone answers `/metrics`.
  - Neither server says at start where model answers will come from (the tester's fourth finding).

## Tested

- `native_routes` (all, now byte for byte); `built_server_tables`.
- `build_server` (5), now asserting the empty health answers and the reordered 405 body.
- `corvid-driver` `server_render` unit test.

## Not tested

- Other both-servers test files that compare JSON as values. They still compare that way; CI runs them, and they pass on values.
