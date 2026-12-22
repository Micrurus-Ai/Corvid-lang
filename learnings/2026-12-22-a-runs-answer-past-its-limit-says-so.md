# A run's answer past what a run keeps says so

Under `corvid serve`, a run (called with `Prefer: respond-async`) keeps its action's answer for `GET /runs/<run>` up to 8 MB. When an action that is not a stream answers more, the run now says so in its result, with the answer's size, and ends as the action did:

```json
{"status": 200, "body": {"answer_not_kept": "the action's answer came to 10.1 MB, more than the 8 MB a run keeps, so it is not kept", "answer_bytes": 10485791}}
```

Before, `body` was `""`, which a page or an assistant read as the answer. To read such an answer, call the action without `Prefer: respond-async`. A built server gives no run receipts yet. See [action runs](../docs/reference/action-runs.md).
