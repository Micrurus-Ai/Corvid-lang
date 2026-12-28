# A call that never answered is recorded as stopped

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, a person's record of a call (`GET /__activity`, `GET /__activity/<id>`) said `pending` for ever when the call's request never answered. It now ends, in two statuses that already exist:

| What happened | before | now |
| --- | --- | --- |
| The server was stopped and the call was still running when its 30-second drain deadline passed | `{"status": "pending"}` | `{"status": "failed", "at_ms": ..., "error": {"public": "the server stopped before this call answered"}}`, written before the server exits |
| The server's process was killed, lost power or crashed while the call ran | `{"status": "pending"}` | the same `failed` record, written when a server next starts on that data directory |
| The caller closed its connection to a plain action before it answered | `{"status": "pending"}` | `{"status": "cancelled", "at_ms": ..., "reason": "the caller left before this call answered"}`, written when the server notices |
| A run started with `Prefer: respond-async` was still running when the server stopped | `{"status": "pending"}` | the same `failed` record |

No status is new, and no field is renamed. What the call did before it was stopped is kept, and nothing is undone, as when a run is cancelled.

`at_ms` is when the server recorded it. For a killed server that is when the next one started, not when the first one died.

A record still says `pending` while something can end it: its person has yet to confirm it, a reviewer has yet to decide it, it is a durable run in the queue, or a server that is still running is working on it. Two servers may share one data directory: a server that starts leaves a call another live server is running as it is.

**Records an earlier release wrote** read back unchanged, with one exception that is the point of this change: a call an earlier release left `pending`, that nobody is to confirm or decide and that is not a durable run's, is recorded as stopped the first time this release starts on that data directory. If a server of the earlier release is still running on the same directory at that moment, a call it is working on is recorded as stopped too, and is corrected when it ends.

The activity panel a page shows says "Failed: the server stopped before this call answered" and "Stopped: the caller left before this call answered", where it said "Not run yet".

A caller that leaves a plain action stops the call at its next step, as before; only the record changed. A call that must finish whether or not its caller stays is made as a run, with `Prefer: respond-async`.

## Why

A person, an assistant or an operator reading `pending` could not tell a call that was running from one that was gone, and waited on a call that would never end.

## Who is affected

A program or assistant that reads `/__activity` and treats `pending` as "still running". It sees fewer calls pending. A dashboard that counts `failed` or `cancelled` counts these calls now.

A built server (`corvid build --target=server`) records each of these in the same words. There, a caller that leaves a plain action used to let the call run on until it ended or met the 30-second handler limit, when it was recorded `failed`; now the call is stopped when the caller leaves and recorded `cancelled`, as on `corvid serve`.

## What to do

Nothing, unless a program waited on `pending` records that would never end: it now sees them end. Read `error.public` or `reason` to tell why.
