# A built server records a call it cut off

A server built with `corvid build --target=server` now records a call it never answered as `corvid serve` does:

- a call still running when the 30-second drain deadline passes is recorded `failed`, "the server stopped before this call answered", before the server exits;
- a call a killed server was running is recorded the same way when a server next starts on that data directory.

A person's record (`GET /__activity`) then reads the same on both servers. Each start of a built server holds a lock in `server-starts/` in its data directory while it runs, as `corvid serve` does, so several servers may share one directory.

A caller that leaves a plain action on a built server stops the call at once, and the record says `cancelled`, "the caller left before this call answered", as on `corvid serve`. A route that is not an action, and a call made by nobody signed in, have no record, and a built server still lets them run on when the caller leaves.

The reference is [action runs](../docs/reference/action-runs.md#when-a-call-never-answers).
