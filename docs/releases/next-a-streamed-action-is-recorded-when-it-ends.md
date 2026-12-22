# A streamed action is recorded when its stream ends

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, the person's record of a call to an action that returns `Stream<T>` (`GET /__activity` and `GET /__activity/<id>`) used to say `succeeded` the moment the action handed its stream over, before any item was sent, with `"result": {"public": "a stream has no single JSON form"}`. A stream that then failed, or that its caller left, still read as succeeded.

Now the record says `pending` while the stream is sent and is written once, when it ends:

```corvid
action watch(from: Int) -> Stream<Int> requires authenticated:
    for i in [0, 1, 2]:
        yield from + i
```

| How the stream ended | `execution` before | `execution` now |
| --- | --- | --- |
| still being sent | `{"status": "succeeded", "result": {"public": "a stream has no single JSON form"}}` | `{"status": "pending"}` |
| `completed` after three items | the same | `{"status": "succeeded", "result": null, "items_sent": 3}` |
| `failed` after one item | the same | `{"status": "failed", "error": {"public": "<the failed event's sentence>"}, "items_sent": 1}` |
| the caller left after two items | the same | `{"status": "cancelled", "reason": "the caller left before the stream ended", "items_sent": 2}` |

Each ended record also has `at_ms`, as before. A call whose answer is not a stream is recorded as before, with no `items_sent`. Records written by an earlier release read back unchanged.

The activity panel on a page says "Done (3 items sent)", "Failed: ... (1 item sent)" or "Stopped: the caller left before the stream ended (2 items sent)".

## Why

The person, and an assistant reading their record, were told a call succeeded that had not, and could not tell a stream of three items from one of none.

## Who is affected

A program or assistant that reads `/__activity` for actions that return a stream. It now sees `pending` while the stream runs, and a fourth status, `cancelled`, when the caller left. A reader that read `result` of such a call for the old sentence now finds `null` and the count in `items_sent`.

## What to do

Treat `cancelled` as a call that was stopped before it ended, and read `items_sent` for how much of the stream was sent. Nothing else.
