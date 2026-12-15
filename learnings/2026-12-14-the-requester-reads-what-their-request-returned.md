# 2026-12-14: polling an approval now gives you the result

When your request needs approval you get `202` and an address to poll. Once a reviewer approves, that address now carries what your request returned:

```text
GET /__approvals/ap_1  ->  {"id": "ap_1", "action": "IssueRefund", "status": "approved", "result": {"refund": 42}}
```

- Only the person who asked, and reviewers, can read it.
- If you can no longer make that request (a permission was taken away), you read `approved` without the result.
- It is kept as long after the decision as the request was allowed to wait for one (`expires_ms` in the action's `@approval`). After that you get `result_kept_until_ms` in its place.
- A result over about one megabyte is not kept; you get `result_too_large: true`.
- With `CORVID_SERVE_DATA_DIR` set, results survive a restart, as held requests do.
