# A streamed action's run ends with its stream

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, a run of an action that returns `Stream<T>` (started with `Prefer: respond-async` and followed through `GET /runs/<run>` or `GET /runs/<run>/progress`) ended `succeeded` whatever its stream did. Now it ends as its stream did:

```corvid
prompt answer(q: String) -> String:
    "Answer {q}."

action tell(items: List<String>) -> Stream<String> requires permission("board.edit"):
    for item in items:
        yield answer(item)
```

| How the stream ended | `state` before | `state` now |
| --- | --- | --- |
| still being sent | `running` | `running` |
| `completed` | `succeeded` | `succeeded` |
| `failed` | `succeeded` | `failed` |
| the person cancelled the run while it was sent | `succeeded` | `cancelled`, with the 499 result every cancelled run has |

The `result` of a run that was not cancelled is unchanged: the reply's status and the stream's events as text.

## Why

A page or an assistant following the run was told it went well when its stream failed, and a cancel that stopped the stream was not shown.

## Who is affected

A program or assistant that follows runs of actions that return a stream. It now sees `failed` and `cancelled` for those runs.

## What to do

Nothing, if the reader already handles `failed` and `cancelled` runs, as every run could end in them before.
