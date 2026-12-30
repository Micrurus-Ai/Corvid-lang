# A server declares how long a request may run

This page is the record the next release's notes copy under "What is new". It is not a release's notes by itself.

## What is new

### A request's time limit is declared in the program

A server writes `timeout: 30s`, or `timeout: none` for no limit, and a route or an action may write its own as its first line. A request past its limit is answered `504` with `{"error": "request_timeout", "detail": "this request did not finish within its 30-second limit"}` on both servers. The Application Contract and the OpenAPI description carry each limit.

A program past its limit is stopped between two steps, wherever it is, on both servers. An open `atomic` block rolls back, and one whose commit has begun finishes it first; no `try` sees the stop, and the run and the person's activity say it failed, with that sentence. A streamed answer that waits too long for its next item ends with `event: failed`. Time spent waiting for a person's approval does not count. On a built server, `CORVID_HANDLER_TIMEOUT_MS` is named with a warning when the server starts with it set; it is read only for a server that declares no limit, and not after 2027-06-30.

## `corvid serve` now ends a request that runs too long

`corvid serve` has never limited a request. It now keeps the limit a server declares, so once `timeout: 30s` is written, by you or by `corvid upgrade apply .`, a request that used to finish after a minute under `corvid serve` is answered `504`. Write `timeout: none` to keep what it did.

## What changes in a correct program

A server without `timeout:` is warned about (W0704) and behaves as before: `corvid serve` sets no limit, and a built server keeps `CORVID_HANDLER_TIMEOUT_MS`. In a release on or after 2027-06-30 it stops compiling. `corvid upgrade apply .` writes `timeout: 30s`, the limit a built server already kept; under `corvid serve` that is a new limit, so review it, or write `timeout: none`.

## What was fixed

- An `atomic` block on Postgres whose request was dropped while it waited (its caller left) could hand its connection to the next request with the transaction still open. The connection is now closed, which rolls the block back.
- Under `corvid serve`, the run of a streamed answer was sent to the collector `export:` names as the stream started, without its end. It is sent when the stream ends.

## A built program that is ended by another thread ends with that thread's status

When a thread other than the program's own ended a built program while the program waited on a call, the program's thread found the runtime gone. Its failure could abort the process with a signal before the end's own status: a built server answered a request stopped at its time limit `500` where it should have answered `504`. Now the waiting thread holds, says nothing, and the process ends with the status of the thread that ended it. Besides the time limit, this covers a job runner whose worker went away and a live listener whose database line failed. A `parallel:` block or a fan-out runs its arms on the program's one thread, so a stop in one arm never met this.
