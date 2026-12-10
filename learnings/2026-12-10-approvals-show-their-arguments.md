# 2026-12-10: a reviewer sees what they are approving

A request waiting for approval now carries the arguments of its `approve` statement:

```corvid
approve CloseAsRefunded(id, reason)
```

```json
{"id": "serve-...", "action": "CloseAsRefunded", "arguments": [7, "charged twice"], "requester_actor_id": "hana", "expires_ms": 1796928731960}
```

`GET /__approvals` and `GET /__approvals/<id>` both show them. Before, a reviewer saw only the name.

Write the `approve` with the values a reviewer needs to decide: which record, how much, why. They are what the reviewer is shown.

Not yet: `corvid approvals inspect` does not print them, and an approval is not yet tied to them when the held request re-runs.
