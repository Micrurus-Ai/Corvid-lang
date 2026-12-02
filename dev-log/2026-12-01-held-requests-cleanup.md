# 2026-12-01: A decided approval drops its held request (durable held requests HR-3)

**What shipped.**
- **`corvid approvals deny` and `expire` drop the held request.** When either command decides an approval outside serve, the request held for it in `held_requests.sqlite` is removed too. A decided approval never runs, so its request, possibly holding a person's input, is not kept. Serve's own deny, and an approval found expired at approve time, already dropped it in HR-1.
- **`held_requests::held_store_in` is the one place that names the store's file.** Serve opens it there, and the CLI finds it beside whichever approval store it opened. When there is none, nothing was held on disk, so there is nothing to do.
- **Test:** `serve_held_requests::an_approval_denied_from_the_command_line_drops_its_held_request`.

This completes the [proposal](../docs/proposals/durable-held-requests.md): HR-1 stores and restores, HR-2 re-checks the requester, HR-3 cleans up.
