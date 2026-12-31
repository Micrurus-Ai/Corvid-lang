# A request that never answered is recorded as stopped

**Status:** `corvid serve` built 2026-12-27. A built server calls the same functions (built 2026-12-28, readiness 424 and 426) through a runner that holds its start, as [What a built server calls](#what-a-built-server-calls) says. For point 4 the parent stops the runner, then ends the record itself through `end_if_pending`, so a record the run ended first is kept.

## The weakness

A person's record of a call (`GET /__activity`) starts `pending` and is ended by the run of the call. Three things end the run without ending the record:

1. **The server's drain deadline.** A stopped server gives its requests 30 seconds (`corvid_runtime::server_stop`), then stops anyway. A call still running is cut off and its record says `pending` for ever.
2. **A process that is killed.** Power loss, `SIGKILL`, a crash: every call in flight stays `pending`.
3. **A caller that goes away from a plain action.** `corvid serve` drops the call's work and leaves the record `pending`. A built server lets the work go on and records how it ended. The two servers differ, and one of them never ends the record.

A person, an assistant or an operator reading a record that says `pending` cannot tell whether the call is running, will run, or is gone.

## The rule

**A record says `pending` only while something can still end it.** Something can still end it when:

- the person has yet to confirm it, or a reviewer has yet to decide it (its `confirmation` or `approval` is `pending`); or
- a durable queue holds it (a durable run, which a worker takes again after a restart); or
- a request in a server that is still alive is running it.

Any other pending record is a call whose request never answered, and is ended by one function, the same on both servers.

### (a) How a server knows a pending record is not a live request's

**Each start of a server has an ID, and each record says which start last worked on it.** `ServerStart::begin(data_dir)` makes the ID and takes an operating-system lock on `<data dir>/server-starts/<id>.lock` for as long as the server runs. It is the mechanism an approval's decider already uses to say it is alive, moved to `corvid_runtime::live_process` so both use one copy. The operating system releases the lock when the process ends, however it ends. So "is the start that holds this record alive?" is asked of the lock, never guessed from a clock.

The activity store is opened for a start (`ActivityStore::open(path)?.held_by(start.id())`). Every write that moves a call on (a new record, its confirmation, its approval, its execution) puts that start's ID in the record's `held_by` column. A durable run's record is handed to the queue instead (`ActivityStore::hand_to_queue`).

When a server starts, `unanswered_calls::end_calls_of_ended_starts` ends each unanswered record whose start's lock is free, then removes the lock files killed servers left behind.

**Several live servers may share one data directory.** A record held by a start whose lock is held is another live server's, and is left alone. No heartbeat and no lease time is needed, so nothing is closed early because a server was slow, and nothing waits out a timeout after a server died. Refusing a second server on one directory was considered and not chosen: it would break a deployment that works today for no gain the lock does not already give.

**Records written before this change** have no `held_by`. A pending one that nobody is to confirm or decide, and that no durable run owns, is ended at the next start: no live process of this release can hold a record without the mark. `corvid serve` first hands the record of each unended durable run to the queue, so a run that waits across the upgrade keeps its record `pending`. If a server of an earlier release is still running on the same directory while a newer one starts (a rolling upgrade), a call the older server is running is recorded as stopped, and is corrected when it ends, because a run's own ending is always written.

### (b) What the record says

**No new status.** [What may change](../stability.md) promises that data an earlier release wrote is read by every later one, and that output for programs keeps its field names; fields may be added. A client written against today's records waits for `succeeded`, `returned`, `failed`, `refused` or `cancelled`, so a new terminal word would leave it waiting. The two cases fit two statuses that exist:

| What happened | `execution` |
| --- | --- |
| The server stopped, or was killed, before the call answered | `{"status": "failed", "at_ms": ..., "error": {"public": "the server stopped before this call answered"}}` |
| The caller left before a plain action answered | `{"status": "cancelled", "at_ms": ..., "reason": "the caller left before this call answered"}` |

`failed` already means "the call did not answer: a fault, a passed limit, a stop or a stream that failed" ([a returned error is not a failure](../releases/next-a-returned-error-is-not-a-failure.md)). `cancelled` already means "stopped before it ended, by no failure of its own", and is what a stream whose caller left says. The activity panel reads both without a change: "Failed: the server stopped before this call answered", "Stopped: the caller left before this call answered".

`at_ms` is when the server recorded it: at its drain deadline, or, for a killed process, when the next server started. The record does not claim to know when the process died.

### (c) A caller that leaves a plain action

**A call belongs to its caller's connection. When the caller leaves before the answer, the call is stopped at its next step, and its record says `cancelled` with the reason above, written at the moment the server notices.** What the call did before that is kept and nothing is undone, exactly as when the person who started a run cancels it. Its steps are in its run's trace.

**A call that must outlive its caller is made as a run** (`Prefer: respond-async`). A run is bound to the person, not to a connection, so the caller leaving changes nothing.

Why stopping, and not running on to the end:

- It is the rule a stream already follows, so there is one rule: a caller that leaves stops its call.
- Nobody is left to read the answer, and a call that reaches a model keeps spending until it ends.
- The author chooses in the open: a plain call for work whose answer the caller waits for, a run for work that must finish.
- It is what `corvid serve` does today, so no program on the interpreter changes meaning; only the record changes, from `pending` for ever to `cancelled`.

A stopped call can leave an action half done, as a cancelled run can. That is why the record says it was stopped, never that it failed or succeeded, and why its trace keeps each step.

An idempotency key is not affected: an unfinished call frees its key (`answered_calls::UNFINISHED_AFTER_MS`), as before.

### (d) At a drain deadline

When a stopped server has waited out its deadline, or its requests ended sooner, it calls `unanswered_calls::end_calls_of(&store, &start, now)` before it exits. Every call it is cutting off is recorded as stopped by the server at once, so an ordinary stop never needs the next start to tidy up. The start-time rule is the backstop for a process that had no chance to do this.

A stream cut off the same way says the server stopped, not that its caller left: a stream's own ending is written only while the record is pending.

## The three tiers

- **Backend:** the record is the backend's, and the rule is one function both servers call.
- **Interface:** the generated activity panel already words `failed` and `cancelled`; a person now reads "Failed: the server stopped before this call answered" where the panel said "Not run yet" for ever.
- **AI:** an assistant reading its person's activity sees that a call it made was stopped and can decide to make it again, instead of waiting on a call that is gone.

## What a built server calls

A built server is a parent process that starts a route runner for each request. It needs the same four things, all in `corvid_runtime`, none of which needs the interpreter:

1. **At start, once it has its data directory and before it listens:**
   `let start = corvid_runtime::unanswered_calls::ServerStart::begin(Some(&data_dir))?;` and keep `start` alive for the life of the process. With no data directory (`CORVID_SERVE_STATE=memory`), `ServerStart::begin(None)`.
   Then `corvid_runtime::unanswered_calls::end_calls_of_ended_starts(&store, Some(&data_dir), now_ms)`, with `store` the activity store at `<data dir>/activity.sqlite`, opened with `.held_by(start.id())`.
2. **For each route runner it starts:** set `corvid_runtime::unanswered_calls::SERVER_START_ENV` (`CORVID_SERVER_START`) to `start.id()` in the runner's environment. The runner's `activity_store()` (`ffi_bridge/action_endpoint_exports.rs`) passes the store it opens through `corvid_runtime::unanswered_calls::for_runner(store)`, which reads that setting; that one call is the runner's whole part, and it leaves the store as it is when the setting is absent.
3. **At its drain deadline, and at an ordinary stop, before it exits:** `corvid_runtime::unanswered_calls::end_calls_of(&store, &start, now_ms)`, after it has stopped its runners.
4. **A caller that leaves a plain action:** when the parent notices the connection closed while the runner works, it stops the runner, in place of letting it run to the handler limit, and the record is ended with `Execution::caller_left(now_ms)`. The cancel line on the runner's standard input (`run_receipts::CANCEL_LINE`) stops it at its next call, but the runner records that stop today as its person's (`Execution::stopped_by_person`); the record of a caller that left must say `caller_left`, so the runner is told which, or the parent ends the record itself through `end_if_pending` before it stops the runner and the runner's own ending is written only while the record is pending.

One thing a parent with runners has that `corvid serve` has not: a parent that is killed can leave a runner alive for a moment. The next start then records that runner's call as stopped, and the runner's own ending, written when it ends, corrects it.

The test `a_stopped_server_finishes_its_requests` holds `corvid serve`'s record as stopped and the built server's as it is today; when the built server calls these, its assertion becomes `from_built == from_serve` again.

## Alternatives considered

- **Guess from time** ("pending for more than an hour is stopped"). Wrong both ways: a slow call is closed while it runs, and a dead one reads `pending` for an hour.
- **A heartbeat or lease on the start ID.** Works, but needs a timeout, a writer thread and a clock. The lock is exact and costs nothing while the server runs.
- **A new status `stopped`.** Clearer by a word, but every client that waits for a terminal status would wait for ever on it.
- **Let a plain action run on after its caller left.** Kept as what a run does. As the rule for a plain call it would change what `corvid serve` does to a correct program and leave model spend running with nobody to read the answer.

## Out of scope, and filed

- A route's handler (not an action) has no record. A caller leaving it is dropped by `corvid serve` and runs on in a built server. Filed.
- A stopped `corvid serve` does not wait for runs started with `Prefer: respond-async`: they are cut off when its connections have drained, and are now recorded as stopped. Waiting for them inside the deadline is filed.
- A run's own state at `/runs/<run>` lives in the server's memory on both servers, so nothing of it is left to say `pending` after a restart.
