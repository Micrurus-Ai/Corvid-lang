# 2026-12-28: an approval that was not needed says so

Approving a request runs it again from its start. If it then ends without reaching its `approve`, because the row it was about is gone, say, its work is done and nothing was approved. Everyone who reads that approval now reads `not_needed`:

```json
{"action": "MarkLost", "status": "not_needed", "ran": "yes", "detail": "This ran without needing approval, so nobody approved or denied it.", "result": "There is no such loan"}
```

Before this, only the reviewer who pressed Approve was told `not_needed`. The person who asked read `denied`, of a request nobody denied and which ran.

What to know:

- An approval's `status` is `pending`, then `approved`, `denied`, `expired` or `not_needed`. A program that waits on one ends its wait on any of the last four.
- `ran` is unchanged: `yes` for `approved` and `not_needed`.
- The record of the call (`/__activity`) says the review was not needed, where it stayed waiting.
- `409 approval_already_decided` has a `detail` that says how the request ended, and that sentence is what a reviewer's browser shows.
- Approvals closed this way by an earlier release stay `denied` with `ran: "yes"`.
- `corvid serve` and a built server answer alike.
