# 2026-12-10: an approval covers what the reviewer was shown

When a reviewer approves a request, the held request runs again from its start. It is now allowed to ask for exactly the call the reviewer was shown, once.

If the data changed while the request waited, so that it now asks for something else, it does not run:

```json
{"error": "approval_changed", "detail": "the request did not run as shown: it was approved as `Refund(1, 10)` and now asks for `Refund(1, 500)`, which nobody was shown. Deny this approval and ask the person to send the request again.", "approval_status": "pending"}
```

What to know:

- Put in the `approve` the values that matter to the decision. A change to any of them between asking and approving stops the request.
- A request with two `approve` statements stops at the second, which nobody was shown. Approving a chain of them step by step is not built yet.
- If the request no longer reaches its `approve` at all, it runs to its end and the approval is closed as `not_needed`.
- Before this, the re-run answered yes to every `approve` it reached.
