# 2026-12-10: the person who approves has a page

Open `/__approvals` in a browser, signed in as someone whose role may decide approvals. The page lists what is waiting:

```text
CloseAsRefunded(7, "charged twice")
asked by hana 2 minutes ago; expires in 13 minutes
risk: refund · data: ticket · cost limit: $0.0 · cannot be undone
[Approve] [Deny]
```

Approve runs the held request and shows what it returned. Deny drops it.

What to know:

- Nothing is added to your program. Any route with `@approval(...)` gets the page.
- A program asking the same address still gets JSON.
- You cannot decide a request you made; it is listed without buttons.
- Someone whose role may not decide approvals gets no list.
- To try it locally, run `corvid serve --dev-sign-in` and sign in under two names.

Not yet: the person who asked sees only a short notice with the approval's id; the approver is not notified; a signed-out browser is refused instead of sent to sign in.
