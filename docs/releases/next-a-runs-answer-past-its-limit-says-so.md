# A run's answer past what a run keeps says so

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, a run (started with `Prefer: respond-async`) keeps its action's answer for `GET /runs/<run>` up to 8 MB. A run of an action that is not a stream and answered more than that kept nothing: it ended `succeeded` with `result.body` `""`, and nothing said why.

Now:

| | before | now |
| --- | --- | --- |
| `result.body` of a run whose answer, not a stream, is over 8 MB | `""` | `{"answer_not_kept": "the action's answer came to 10.1 MB, more than the 8 MB a run keeps, so it is not kept", "answer_bytes": 10485791}` |

The run's state and `result.status` are the ones the action answered, as before. An answer up to 8 MB, a streamed run and a cancelled run answer as before. This holds for transient and durable runs alike.

## Why

A page or an assistant following a run read the empty body as the action's answer.

## Who is affected

A page or program that reads `result.body` of a run whose action can answer more than 8 MB.

## What to do

When `result.body` has `answer_not_kept`, the answer was larger than a run keeps: call the action without `Prefer: respond-async` to read the answer itself. `answer_bytes` is its size.
