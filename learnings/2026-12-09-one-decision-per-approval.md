# 2026-12-09: approving twice runs the request once

If two approvals of the same held request reach the server together (a double click, a retry), the first runs it. The second answers:

```json
{"error": "decision_in_progress", "id": "..."}
```

with status 409. A denial sent while an approval is running gets the same answer. Read the approval again to see how it ended.

Before this, both approvals ran the request.

`/readyz` now answers 503 `{"error": "not_ready"}` when the approval queue or the sign-in store does not answer; the reason is in the server's log. `/healthz` is unchanged.

Limit today: the guard is per server process. Do not run two `corvid serve` processes on one data directory.
