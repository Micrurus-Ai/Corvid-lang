# A streamed run's result says what was sent

Readiness item 293, issue #1186. Proposal: [`docs/proposals/a-streamed-runs-result-in-its-own-words.md`](../docs/proposals/a-streamed-runs-result-in-its-own-words.md). This is its slice 1.

**What was wrong.** Under `corvid serve`, a run of an action that returns `Stream<T>` gave its result as the stream's event text, `{"status": 200, "body": "event: chunk\n..."}`, whether the stream completed or failed. And a run read at most 8 MB of the stream. A test with ten one-megabyte items, run on the code before this change, showed what happened past that: the server stopped reading, which dropped the stream after 8 items; the run ended `cancelled` with `result.body` `""`; the person's record said `cancelled`, "the caller left before the stream ended", `items_sent` 8. Nobody left.

**Decisions.**

- The result is `{"items": [...], "items_sent": N, "ended": "completed" | "failed", "detail": ...}` inside the usual `{status, body}`, so every run's result keeps one envelope. `status` stays `200`, the status the caller was sent.
- The items are taken as the stream encodes them for its `chunk` events (`route_stream::OnStreamItem`), never by parsing the event text back. The count and the end come from the one end report the record is written from, so the result and the record cannot disagree.
- Past 8 MB of items the run keeps the count only, frees the items it held, gives no partial list, and says why in `items_not_kept`. The stream is read to its end, so the run ends as the stream did.
- A run its person cancels keeps the one answer every cancelled run has.
- Following the items live is later (item 299): it needs a catch-up rule for a page that reconnects.
- The keeping rule and the result's words are in `corvid_runtime::streamed_result`, for a built server's runs when they exist. `settled` in `serve_cmd/actions.rs` is still the one place a streamed run is settled; transient and durable runs read its result through one function, `action_runs::reply_result`, which replaced two copies of the same reading.

**Found and filed.** Item 301: a run of an action that is not a stream and answers more than 8 MB keeps `""` as its answer, read in the code.

**Tested.** See the pull request.
