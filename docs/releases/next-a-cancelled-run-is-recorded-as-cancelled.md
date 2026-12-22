# A run the person cancelled is recorded as cancelled

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, when the person who started a run cancels it (`POST /runs/<run>/cancel`), the run already ended `cancelled`, but the person's record of the call (`GET /__activity` and `GET /__activity/<id>`) said `failed`. A durable run cancelled while it was queued or waiting kept its record `pending` for good. The server's log said the run failed with "parallel arm cancelled after a sibling failed", where nothing failed.

Now, for every kind of run:

| | before | now |
| --- | --- | --- |
| the record's `execution` | `{"status": "failed", "error": {"public": "..."}}`, or `{"status": "pending"}` for a durable run cancelled in the queue | `{"status": "cancelled", "reason": "the person who started the run stopped it"}` |
| the server's log | a line saying `POST /actions/<name>` failed, with "parallel arm cancelled after a sibling failed" | `POST /actions/<name>: stopped, because the person who started the run cancelled it` |

Each ended record has `at_ms`, as before. A run that finished before it reached a point where it could stop keeps its result, as before. Records written by an earlier release read back unchanged.

## Why

The person, and an assistant reading their record, were told a call failed that they had stopped themselves, and an operator reading the log looked for a failure that never happened.

## Who is affected

A program or assistant that reads `/__activity` for actions started as runs and cancelled. It sees `cancelled`, the status a stream whose caller left already has, in place of `failed`.

## What to do

Treat `cancelled` as a call that was stopped before it ended. Nothing else.
