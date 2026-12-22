# Built servers serve verified webhooks

**What.** A route declared `verified <scheme>(secret: ..., within: ...)` now runs on a built server (`corvid build --target server`), where it was refused ("runs under `corvid serve` only for now"). The design is `docs/proposals/built-servers-serve-verified-webhooks.md`.

**How.**
- **One check.** Serve's webhook logic that does not depend on axum moved, as a pure move in its own commit (Desktop agreed), to `corvid_runtime::webhook_route`. That covers loading the scheme and secret at start, verifying one delivery, and emitting its events. Serve keeps its header map and its axum `401`. The verifier itself is still `corvid-connector-runtime`'s.
- **The runner checks.** The route runner reads the delivery whole, checks it before anything reads it, and keeps the bytes for the route's `body`. It gets the clause from codegen's table, which takes it from the program's `IrWebhookVerification`, so the window is the one the source declares. A refusal prints serve's body and exits with `UNAUTHENTICATED_EXIT`, which the server already answers `401`. As in serve, the body skips fields it does not declare, through a decoder option the runner now has.
- **Only the headers it needs.** The generated server hands the runner only the headers its scheme signs with (`RouteWebhook::header_names`), as `CORVID_ROUTE_HEADERS`. A header sent more than once keeps its first value, as serve reads it.
- **At start.** The server's start-up check (`CORVID_WEBHOOKS_CHECK`) loads every verified route's secret, so a missing one stops the server with serve's sentence.
- **Library builds.** These keep `VerifiedRouteNotNative`.

**Found and filed.** Market readiness 280: neither server records a delivery's check in a trace. Serve emits `webhook.verified` and `webhook.refused` on its server runtime, whose events reach no file, though its comment and the original proposal say the trace records each delivery. A built server records a refused delivery as a run, which serve does not. The test compares answers, not traces, until the rule is decided once for both. Serve's half is Desktop's, and Desktop has been told.

**Tested.**
- `a_verified_webhook_answers_alike_on_both_servers`, on both servers:
  - six deliveries: genuine; signed four minutes ago; changed body; another key; unsigned; signed ten minutes ago against a five-minute window. Each server answers each the same.
  - the secret is in no answer, no log and no trace file.
  - neither server starts without the secret, and both say the same sentence.
  - The first run failed because the build's scan still refused verified routes, and it now passes.
- `serve_webhooks` (4), `ship_fly`, `ship_plan`, `native_routes` (30), driver library (294).

**Not tested.** A `github`, `slack`, `standard-webhooks` or `linear` delivery on a built server. These schemes share the code path, but GitHub's usual `Bytes` body is refused on a built server. Linux and Windows run in CI.
