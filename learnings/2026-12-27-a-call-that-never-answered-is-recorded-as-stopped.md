# A call that never answered is recorded as stopped

A person's record of a call (`GET /__activity`) no longer says `pending` for ever when the call's request never answered. Under `corvid serve`:

| What happened | The record's `execution` |
| --- | --- |
| The server was stopped and the call outlasted its 30-second drain deadline | `{"status": "failed", "error": {"public": "the server stopped before this call answered"}}` |
| The server was killed, lost power or crashed | the same, written when a server next starts on that data directory |
| The caller closed its connection to a plain action | `{"status": "cancelled", "reason": "the caller left before this call answered"}` |

Each has `at_ms`, the time the server recorded it.

What to know:

- **A plain call belongs to its caller's connection.** If the caller leaves, the call is stopped at its next step. What it did before is kept; nothing is undone.
- **A run belongs to the person who started it.** Send `Prefer: respond-async` for work that must finish whether or not anyone waits:

  ```sh
  curl -X POST https://app.example/actions/import_orders -H 'Prefer: respond-async' ...
  ```

- **`pending` now means something can still end the call:** its person has yet to confirm it, a reviewer has yet to decide it, it is a durable run in the queue, or a running server is working on it.
- **Several servers may share one data directory.** Each holds a lock in `server-starts/` there while it runs, so a server that starts ends only the calls of servers that are gone.
- A call an earlier release left `pending` for good is recorded as stopped the first time this release starts on that data directory.

Not built yet: a server made with `corvid build --target=server` still leaves such a call `pending`. It will record the same statuses in the same words.

The reference is [action runs](../docs/reference/action-runs.md#when-a-call-never-answers).
