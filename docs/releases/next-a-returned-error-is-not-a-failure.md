# A returned error is recorded apart from a failure

This page is the record the next release's notes copy under its own heading, because what a person's record of a call says changed for a program that worked on the last release. It is not a release's notes by itself.

## What changed

A call whose action returns one of the error cases it declares (`return Err(Missing(card))`) is recorded with the status `returned` in the person's activity (`GET /__activity`, `GET /__activity/<id>`), on `corvid serve` and in a built server alike:

- before: `{"status": "failed", "at_ms": ..., "error": {"card": 0}}`
- now: `{"status": "returned", "at_ms": ..., "error": {"card": 0}}`

`error` holds the same value as before. `failed` now means only that the call did not answer: a fault, a passed limit, a stop or a stream that failed. Its `error` is `{"public": ...}`, the sentence the caller was given, as before.

The activity panel a page shows says "Not done: <case>" for such a call, where it said "Failed: <case>". It names the case when the error is a choice's variant (`Not found`, written as words); for an error that is a record, such as `Missing { card }`, it says "Not done: the action's declared error".

A run started with `Prefer: respond-async` says the same. Its state (`GET /runs/<run>`, its progress stream at `/runs/<run>/progress`, a durable run's stored record) ends `returned` for a returned error, on `corvid serve` and in a built server alike:

- before: `{"state": "failed", "result": {"status": 422, "body": ...}, ...}`
- now: `{"state": "returned", "result": {"status": 422, "body": ...}, ...}`

`result` is unchanged. A run that did not answer still ends `failed`. `corvid act` on a durable action stops following a run that ended `returned`, prints its error with the word `returned`, and exits 1, as it does for `failed`: the action did not do the work asked. A page's run progress says "Not done: Not found." (the case, as the activity panel names it), or "Not done (HTTP 422)." when the reply names no case, where it said "Action failed (HTTP 422).".

## Who is affected

A page script, tool or dashboard that reads `execution.status` from `/__activity` and counts `failed`, or that matches the panel's words "Failed:". A client that reads a run's `state` and waits until it is `succeeded`, `failed` or `cancelled` must add `returned`, or it waits on a run that has ended.

## What to do

Read `returned` as an answer the action gave, not a failure. To count every call that did not succeed as before, count `returned` and `failed` together.

Records written before this release are read as they were written: a returned error recorded then still says `failed`, in a person's activity and in a durable run's stored state alike. They are not rewritten.
