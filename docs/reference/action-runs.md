# Action runs

A served action that takes a while, such as one that fans out over many items or waits hours for a provider's batch, can be started as a **run**. A run can be followed while it works, read again later, and cancelled. A page and an assistant use the same protocol, with the same permissions.

The contract advertises it on every action that requires a sign-in:

```json
"progress": {
  "prefer": "respond-async",
  "status": "/runs/{run}",
  "stream": "/runs/{run}/progress",
  "cancel": "/runs/{run}/cancel"
}
```

An action that can reach a `with batch` prompt is also marked `"durable": true`. It is only ever started as a run: a plain POST to it answers `409 respond_async_required`.

**Where it runs.** `corvid serve` and a server built with `corvid build --target server` give a run, its state, its progress and its cancel alike. One thing is not built yet: a built server does not run a `"durable": true` action, and `corvid build --target server` refuses a program that has one, naming the action; `corvid serve` runs it.

## Starting a run

Send the ordinary action POST with `Prefer: respond-async`. Every check runs as for any call: input validation, CSRF, permissions, confirmations and approvals. The server then answers:

```text
202 Accepted
Location: /runs/r3Fk...
{"kind": "action_run", "run": "r3Fk...", "progress": "/runs/r3Fk.../progress"}
```

An action that runs without a sign-in has no one to bind a run to, so `Prefer: respond-async` on it answers `400 respond_async_needs_sign_in`. Never retry the POST automatically. Reopening a page reads the same run.

From the command line, `corvid act --server <url> --token-file <file> <action> ...` starts a durable action as a run with a grant and follows it to its end ([CLI reference](cli.md#calling-an-action-from-the-command-line)).

A server declares how many durable runs may be busy at once (`runs at once: 4` in its `server` block). One durable action can also be held to fewer, so it cannot take every slot, with the same line among its first lines:

<!-- corvid-context archive
type ArchiveReport:
    documents: Int

agent summarize_all(folder: String) -> ArchiveReport:
    return ArchiveReport(0)

identity people:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("main")
    roles:
        staff: "archive.read"
-->

```corvid in archive
action summarize_archive(folder: String) -> ArchiveReport requires role("staff"):
    runs at once: 1
    assistants: confirm "Summarize every document in the folder"
    return summarize_all(folder)
```

A second run of `summarize_archive` stays `queued` while one works, and runs of other actions take the server's free slots. The count is from 1 to the server's own, and `corvid serve` refuses it on an action that does not run as a durable job.

## Retrying a call safely

A server that declares `retries answered for: 24 hours` keeps each action call's answer for that long after the call answers, however long the call took. A caller names an attempt with an `Idempotency-Key` header (any 1 to 255 visible characters, such as a UUID) and sends the same key when it retries. The first call runs; a retry from the same person, to the same action, with the same key and the same request body, gets the kept answer (status, headers and body, marked `Idempotent-Replayed: true`) and the action does not run again. That holds after a restart too, since answers are kept in the data directory. A retried run start returns the same run receipt.

- The same key with another input: `422 idempotency_key_reused`.
- A retry while the first call still runs: `409 retry_in_progress`.
- A retry after the first call stopped without an answer: the caller left a plain call, or the server stopped or crashed while it ran. When the caller left, the server that stopped the call keeps its answer as it stops it, and a retry gets it at once. When the server stopped or crashed, nothing was kept, and a retry gets `409 retry_in_progress` while the first call may still be running: a call that still runs says so every minute, so however long it runs, a retry is told it still runs and the action is not started beside it. Once the first call has been silent for three minutes, it is judged stopped part way. Either way, a retry gets `409 call_stopped_part_way`, "the first call with this key stopped before it answered, and may have done part of its work; look at what it did before you send it again with a new key", with `run` naming the first call's run when it is known. That answer is kept for the declared time like any other, so the action never runs a second time under the key: to run it again, send a new key, after looking at what the first call did. If the first call answers after all (its machine slept, or its store was busy), its answer replaces the stopped one, and a later retry gets it. A call the server stopped at its time limit is not this case: its `504` is kept, and a retry gets it.
- A key to a server that declares no `retries answered for:`, or to an action that needs no sign-in: `400`, so no caller believes it is protected when it is not.
- A key to an action that answers a stream: `400 retry_key_on_a_stream`, "a call that answers a stream cannot be retried by key; send it without `Idempotency-Key`". A stream is sent as it is made and is not kept to be sent again. The action does not run and nothing is kept, so the same call again gets the same refusal.
- The store that keeps the answers stays busy for longer than a call waits for it (five seconds): `503 store_busy`, "the store that keeps answers for retried calls is busy, so this call was not run; send it again with the same `Idempotency-Key`". The action did not run and nothing was kept, so the same call with the same key is safe to send again. This happens when the disk under the data directory stalls, when another process holds the store, or when more calls arrive at once than the disk can write in that time.
- The store that keeps the answers fails for another reason, such as a full disk: `500 store_failed`, "the store that keeps answers for retried calls failed, so this call was not run; the server log has the details". The cause is in the server's log, on the line that names the action.

**Limits today.**
- **A retry waits three minutes to learn that a crashed server's call stopped.** A server that crashed could not say so, so its call is judged stopped only after three minutes of silence.

Which actions take a key is in the application contract: an action that does has `"retry_key": "Idempotency-Key"`, and OpenAPI lists the header on its operation. An action without it (one that answers a stream, or needs no sign-in) refuses a key. `corvid act --server` sends a key only to an action that takes one, and a generated client's method takes a key (`retryKey` in TypeScript, `retry_key` in Python) only for such an action.

## Reading a run

`GET /runs/<run>` answers the run's current state:

```json
{
  "run": "r3Fk...",
  "action": "summarize_each",
  "state": "running",
  "groups": [{"id": "g1", "parent": null, "label": "parallel for doc", "total": 40,
              "running": 6, "completed": 9, "errored": 1, "cancelled": 2, "closed": false}]
}
```

- **`state`:** `running`, or for a durable run `queued` or `waiting` (with `waiting: {reason, finished, total, next_check_ms}` while its provider's batch runs). It ends as `succeeded`, `returned`, `failed` or `cancelled`.
  - `returned`: the action answered with one of the error cases it declares (`return Err(Missing(card))`). It did what it was written to do and did not do the work asked, which is not a failure. Its `result` is the reply the call would have had, the error case with its status. The person's record of the call (`GET /__activity`) says `returned` too.
  - `failed`: the run did not answer: a fault, a passed limit, a provider that stayed down.
  - A durable run recorded by an earlier release says `failed` for a returned error, and is read as it was written.
  - A run of an action that returns `Stream<T>` is `running` until its stream ends, and then ends as the stream did: `succeeded` after its `completed` event, `failed` after its `failed` event, and `cancelled` when its person cancels it.
- **`groups`:** one entry per fan-out. Pending items are `total` minus `running` and the three ended counts. A nested fan-out names its `parent` group and branch.
- **`result`:** once the run has ended, `{"status": <the reply's HTTP status>, "body": <the reply>}`, as the synchronous POST would have answered. A reply that is not a stream is kept up to 8 MB. A larger one is not kept: the run still ends as its action did, with the status it answered, and `body` says so, with the answer's size in bytes, never an empty or cut-off answer:

  ```json
  {"answer_not_kept": "the action's answer came to 10.1 MB, more than the 8 MB a run keeps, so it is not kept", "answer_bytes": 10485791}
  ```

  To read such an answer, call the action without `Prefer: respond-async`.

### A streamed run's result

For an action that returns `Stream<T>`, `result.body` is the stream in JSON, never its event text:

```json
{"status": 200, "body": {"items": ["first", "second"], "items_sent": 2, "ended": "completed"}}
```

- **`items`:** each item sent, in order, as the same JSON its `chunk` event carried.
- **`items_sent`:** how many items were sent. The person's record of the call (`GET /__activity`) has the same count in `execution.items_sent`.
- **`ended`:** `completed` or `failed`, as the stream ended. A failed one has **`detail`**, the sentence its `failed` event carried, which is also the record's `error.public`.
- **`status`:** `200`, the status the stream was answered with before its first item. `ended`, and the run's `state`, say how it ended.

A run keeps up to 8 MB of items, counted as their JSON text. A stream that sends more still runs to its end and ends as it did, `succeeded` when it completed. Its result then has no `items`, so no part of them is taken for all of them, and says why:

```json
{"items_sent": 10, "ended": "completed", "items_not_kept": "the items came to more than 8 MB, more than a run keeps, so only their count is kept"}
```

To read a long stream's items, call the action without `Prefer: respond-async` and read the stream itself. A run's items cannot be followed live through `/runs/<run>/progress` yet; that is planned. A streamed run its person cancels has the result every cancelled run has (below).

`GET /runs/<run>/progress` sends the same snapshots as Server-Sent Events (`event: progress`). The current one comes first, then one each time it changes. The last one carries the run's end state, and the stream then closes. Event ids increase within a run, including across a server restart for a durable run, so a client that reconnects keeps the newest.

## Cancelling a run

`POST /runs/<run>/cancel` stops a run. A session's request carries its CSRF token, as every session POST does.

- **A run still going** answers `202` with its current status.
  - No branch starts its next call, and the run's own code stops at its next model or tool call.
  - Nothing in flight is interrupted.
  - A branch that has passed a non-reversible step, such as a tool not marked reversible, runs to its end.
- **A durable run that is queued or waiting** is cancelled in the queue, ends at once, and answers `200`. No worker takes it again, even after a restart.
- **A run that already ended** answers `200` with its final status, unchanged. If completion won the race, it stays `succeeded`. Cancelling twice is harmless.

A cancelled run ends with `"state": "cancelled"`, and its result is:

```json
{"status": 499, "body": {"error": "cancelled", "detail": "the person who started this run cancelled it"}}
```

Its branch counts are kept: cancelled branches count in `cancelled`. Nothing a cancelled run did is undone. Its steps are in its activity record, where an undoable action offers undo as always.

The person's record of the call (`GET /__activity`) says the same, never `failed`:

```json
{"status": "cancelled", "at_ms": 1766400000000, "reason": "the person who started the run stopped it"}
```

A streamed run's record also has `items_sent`, the items sent before it stopped.

The server's log says `POST /actions/<name>: stopped, because the person who started the run cancelled it`.

## Who may read or cancel a run

Only the person, in the tenant, who started the run, through a session or an assistant grant that still covers the action. The action's own `requires` is checked again on every request. Anyone else gets `404`, so a run's existence is never revealed.

A stream rechecks access before every event and every second while idle. When access is lost it ends without a final snapshot, and the reads then answer `401` or `403`.

## How long a run stays readable

- **An in-memory run** stays readable for 15 minutes after it ends, and a server restart loses it.
- **A durable run** is kept for the server's declared `runs kept:`, from the time it ended, and survives restarts, its fan-out counts included.

## When a call never answers

A person's record of a call (`GET /__activity`) says `pending` only while something can still end it: the person has yet to confirm it, a reviewer has yet to decide it, it is a durable run in the queue, or a server that is running is working on it. A call whose request never answered is ended, in a status its readers already know:

| What happened | The record's `execution` |
| --- | --- |
| The server stopped, and the call was still running when its 30-second drain deadline passed | `{"status": "failed", "at_ms": ..., "error": {"public": "the server stopped before this call answered"}}`, written before the server exits |
| The server's process was killed, lost power or crashed | the same record, written when a server next starts on that data directory |
| The caller closed its connection to a plain action | `{"status": "cancelled", "at_ms": ..., "reason": "the caller left before this call answered"}`, written when the server notices |

**A plain call belongs to its caller's connection.** When the caller leaves, the call is stopped at its next step. What it did before is kept and nothing is undone, as for a cancelled run. **A run belongs to the person who started it**, so a caller that leaves changes nothing: start the action as a run when it must finish whether or not anyone waits. A run still going when the server stops is recorded `failed` as above; an in-memory run is lost with the server, and a durable run is taken again by a worker.

`at_ms` is when the server recorded it: for a killed server, when the next one started.

Several servers may share one data directory. Each start of a server holds a lock in `server-starts/` there for as long as it runs, and each record says which start is working on it, so a server that starts ends only the calls of servers that have ended.

A server built with `corvid build --target=server` records each of these in the same words, and the two kinds of server may share a data directory. When the caller of a plain call leaves, whether an action or a route, signed in or not, a built server stops the call's runner at once, where `corvid serve` stops the call at its next step; what it did before is kept either way.
