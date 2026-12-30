# Why a store failed is in the server's log

When one of Corvid's own stores fails, a caller is told that it failed and what that means for the call. The reason is in the server's log, in one line that names the route: `corvid serve: GET /__delegations failed (store_failed): ...` on `corvid serve`, and `corvid server: ...` on a built server.

If a retried call or a grant answers `500 store_failed`, look for that line. See [the release note](../docs/releases/next-a-store-failure-is-told-without-its-own-words.md).
