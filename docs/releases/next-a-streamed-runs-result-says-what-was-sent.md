# A streamed run's result says what was sent

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, a run of an action that returns `Stream<T>` (started with `Prefer: respond-async`) gave, in `GET /runs/<run>`, the stream's Server-Sent Events as one string. A stream whose items came to more than 8 MB was cut off there: its run ended `cancelled`, its result body was empty, and the person's record of the call said "the caller left before the stream ended", which nobody had.

Now:

| | before | now |
| --- | --- | --- |
| `result.body` of a streamed run | `"event: chunk\ndata: \"ok\"\n\nevent: completed\ndata: null\n\n"` | `{"items": ["ok"], "items_sent": 1, "ended": "completed"}` |
| a stream that failed | the event text, ending in `event: failed` | `{"items": [...], "items_sent": N, "ended": "failed", "detail": "<the failed event's sentence>"}` |
| a stream past 8 MB of items | cut off; the run `cancelled`, `result.body` `""`, the record `cancelled` with "the caller left before the stream ended" | read to its end; the run and its record end as the stream did; `result.body` is `{"items_sent": N, "ended": "completed", "items_not_kept": "the items came to more than 8 MB, more than a run keeps, so only their count is kept"}` |

A streamed run its person cancelled part-way was recorded in `/__activity` as `failed` ("the request handler failed"). It is now recorded `cancelled`, with the reason "the person who started the run stopped it" and `items_sent`, as other cancelled runs are.

`result.status` is `200`, as before. A run that is not a stream, and a run its person cancelled, answer as before. A plain call to a streamed action, without `Prefer: respond-async`, still answers the stream itself.

## Why

A page or an assistant following a run had to parse event-stream text to read its items, and could not tell from the status how the stream ended. A long stream, the call a run is most needed for, was cut off and recorded as left by its caller.

## Who is affected

A page or program that reads `result.body` of a run of a streamed action as text.

## What to do

Read `result.body.items` for the items, `result.body.ended` for how the stream ended, and `result.body.items_sent` for how many items were sent. When `items_not_kept` is there, the items were more than a run keeps: call the action without `Prefer: respond-async` to read them as they come.
