# A returned error is recorded apart from a failure

This page is the record the next release's notes copy under its own heading, because what a person's record of a call says changed for a program that worked on the last release. It is not a release's notes by itself.

## What changed

A call whose action returns one of the error cases it declares (`return Err(Missing(card))`) is recorded with the status `returned` in the person's activity (`GET /__activity`, `GET /__activity/<id>`), on `corvid serve` and in a built server alike:

- before: `{"status": "failed", "at_ms": ..., "error": {"card": 0}}`
- now: `{"status": "returned", "at_ms": ..., "error": {"card": 0}}`

`error` holds the same value as before. `failed` now means only that the call did not answer: a fault, a passed limit, a stop or a stream that failed. Its `error` is `{"public": ...}`, the sentence the caller was given, as before.

The activity panel a page shows says "Not done: Missing" (the case) for such a call, where it said "Failed: Missing".

A run started with `Prefer: respond-async` still ends with the state `failed` for a returned error (`GET /runs/<run>`); that changes in a later release, on both servers together.

## Who is affected

A page script, tool or dashboard that reads `execution.status` from `/__activity` and counts `failed`, or that matches the panel's words "Failed:".

## What to do

Read `returned` as an answer the action gave, not a failure. To count every call that did not succeed as before, count `returned` and `failed` together.

Records written before this release are read as they were written: a returned error recorded then still says `failed`. They are not rewritten.
