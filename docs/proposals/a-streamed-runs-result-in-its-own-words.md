# A streamed run's result in its own words

Status: proposed 2026-12-22, slice 1 built with it. Readiness item 293, issue #1186. It changes what `GET /runs/<run>` answers for an action that returns `Stream<T>`; pages read that answer, so it is a change to the run protocol of [live fan-out progress](live-fan-out-progress.md).

## The problem

Under `corvid serve`, an action called with `Prefer: respond-async` runs as a run, and `GET /runs/<run>` gives its `result` once it ends. For an action that returns `Stream<T>`, that result is

```json
{"status": 200, "body": "event: chunk\ndata: \"ok\"\n\nevent: completed\ndata: null\n\n"}
```

the stream's Server-Sent Events as one string, whether the stream completed or failed. A page or an assistant following the run has to parse event-stream text to read the items, and `status` says nothing about how the stream ended.

A run also keeps at most 8 MB of its reply. A test that streams ten one-megabyte items showed what a longer stream does today: the server stops reading at 8 MB and drops the rest of the stream. The run ends `cancelled`, its result is `{"status": 200, "body": ""}`, and the person's record of the call says `cancelled` with "the caller left before the stream ended". Nobody left: the run cut its own stream off, and called that the caller leaving.

## The design

A streamed run's `result.body` is the stream told in JSON:

```json
{"status": 200, "body": {"items": ["ok", "ok", "ok"], "items_sent": 3, "ended": "completed"}}
```

- **`items`:** each item sent, as the same public JSON the item's `chunk` event carries, in order.
- **`items_sent`:** how many items were sent. It is the same count the person's record of the call keeps (`execution.items_sent`), taken from the same place.
- **`ended`:** `completed` or `failed`, as the stream ended.
- **`detail`:** only when `ended` is `failed`: the same sentence the stream's `failed` event carried, which is also the record's `error.public`.
- **`status`:** the reply's HTTP status, `200`, as before. A stream's status is sent before its first item, so it cannot say how the stream ended; `ended` and the run's `state` say that.

**Past what a run keeps.** The items a run keeps come to at most 8 MB, counted as their JSON text. When a stream outgrows that, the run stops keeping items, frees the ones it kept, and goes on reading the stream to its end. Its result then has no `items`, and says why:

```json
{"items_sent": 10, "ended": "completed", "items_not_kept": "the items came to more than 8 MB, more than a run keeps, so only their count is kept"}
```

The run ends as its stream did, `succeeded` here, and its record says the same. It is never `cancelled` and never "the caller left", because neither happened.

- A partial list is never given. A reader that loops over `items` would otherwise take the first few megabytes for the whole answer.
- The limit stays what it is, 8 MB. It bounds what a server holds per finished run for the 15 minutes a run stays readable. The item count is kept whatever the size.

**Cancelled by its person.** A streamed run its person cancels keeps the answer every cancelled run has, `499` with `{"error": "cancelled", ...}`. One shape for every cancelled run is simpler for a page than a second one for streams.

**Following the items live: later.** `GET /runs/<run>/progress` sends snapshots of counts and labels, never values, and a page that wants the items as they come today calls the action without `Prefer: respond-async` and reads the stream. Sending items through the run's progress feed means deciding how a reconnecting page catches up on items it missed, and how much of that the server keeps. That is its own slice, filed as readiness item 299, after this one.

**One place.** A streamed run is settled in one function, `actions::settled`, which every run goes through: a run with a receipt and a durable run alike. It reads the stream to its end and writes the result from what the stream itself reported as it sent each item and as it ended. The rule for what is kept, and the result's words, live in `corvid_runtime::streamed_result`, where a built server can call them when it has runs.

**Built servers.** A built server answers no run receipts yet; it refuses `Prefer: respond-async`. When it gains runs, it calls `streamed_result` and gives the same answer.

## The three tiers

- **The interface:** a page that started a long streamed action, closed and reopened, reads its result as values it can render, with `JSON.parse` and nothing else, and can tell "the stream failed after 3 items" from "it completed".
- **The backend:** the run's result, its state and the person's record of the call agree on how the stream ended and how many items it sent, because all three are written from the stream's one report of its end.
- **An assistant:** an assistant that started a run on someone's behalf reads typed state: the items, the count and how it ended, instead of scraping event-stream text. A stream too large to keep is said in a sentence it can repeat to the person.

## What a reader of the old shape does

[What may change](../stability.md), "Output meant for programs" and "What a server answers": a run's `result.body` for a streamed action changes from a string to an object, and the run's `state` and the record of a stream past 8 MB change from `cancelled` to how the stream ended. That is a change to what a program reads, so it gets its own heading in the release notes ([next release](../releases/next-a-streamed-runs-result-says-what-was-sent.md)). The run protocol is not covered by the generated clients yet, and `result.status` is unchanged. A reader that parsed the event text reads `result.body.items` instead.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep the event text and add `ended` beside it | Every reader still parses event-stream text to reach the items. |
| `result` becomes the object itself, with no `status`/`body` | Every other run's result is `{status, body}`; a reader would need to know the action streams before reading it. |
| Map a failed stream to a `500` status | The caller was answered `200`; the run's result would claim a status nobody was sent. |
| Keep the first 8 MB of items and mark the list partial | A reader that misses the mark takes part of the answer for all of it. |
| Raise the limit, or keep no limit | A finished run is held for 15 minutes; a long stream would hold its whole text in memory for that long. |
| Parse the event text back into items in the run | A second reading of the stream protocol, which could drift from the one that writes it. The items are taken as the stream encodes them. |

## Slices

1. **Built with this proposal:** the JSON result, the truthful end past 8 MB, and the record agreeing, under `corvid serve`, for runs with a receipt and durable runs.
2. **Readiness item 299:** a run's items can be followed live through `/runs/<run>/progress`, with catch-up on reconnect.
3. **With built servers' runs:** the same answer from a built server, through `streamed_result`.

## Out of scope

- A non-streamed reply over 8 MB, which a run also fails to keep today: filed as readiness item 301.
