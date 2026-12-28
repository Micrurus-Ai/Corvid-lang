# A built server records a call it cut off

A server built with `corvid build --target=server` now records a call it never answered as `corvid serve` does:

- a call still running when the 30-second drain deadline passes is recorded `failed`, "the server stopped before this call answered", before the server exits;
- a call a killed server was running is recorded the same way when a server next starts on that data directory.

A person's record (`GET /__activity`) then reads the same on both servers. Each start of a built server holds a lock in `server-starts/` in its data directory while it runs, as `corvid serve` does, so several servers may share one directory.

Not built yet on a built server: a caller that leaves a plain action lets the call run on, and the record says how it ended, not that the caller left.

The reference is [action runs](../docs/reference/action-runs.md#when-a-call-never-answers).
