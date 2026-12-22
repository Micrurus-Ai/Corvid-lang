# A streamed run's result says what was sent

Under `corvid serve`, a run of an action that returns `Stream<T>` (called with `Prefer: respond-async`) now gives its result, in `GET /runs/<run>`, as JSON: the items sent, how many, and how the stream ended.

```json
{"status": 200, "body": {"items": ["first", "second"], "items_sent": 2, "ended": "completed"}}
```

A stream that failed has `"ended": "failed"` and a `detail` sentence, the same one the person's record of the call keeps. Before, the result was the stream's event text, which a page or an assistant had to parse.

A run keeps up to 8 MB of items. A longer stream now runs to its end and ends as it did; its result keeps the count and says the items were not kept (`items_not_kept`), with no partial list. Before, it was cut off at 8 MB, ended `cancelled`, and its record said the caller had left.

To read a long stream's items as they come, call the action without `Prefer: respond-async`. Following a run's items live through `/runs/<run>/progress` is not built yet. A built server gives no run receipts yet. See [action runs](../docs/reference/action-runs.md#a-streamed-runs-result).
