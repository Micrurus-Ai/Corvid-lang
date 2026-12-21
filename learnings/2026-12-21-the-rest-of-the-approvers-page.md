# The approver's page shows a record in words and a secret as hidden

The approver's page at `/__approvals` showed what an `approve` asks for with each argument as JSON, so a record read as `{"amount":"12.50","reason":"charged twice"}`. It is now written as its fields, each by the label its form shows:

```text
Refund(7, (Amount: "12.50", Reason: "charged twice"))
```

A plain value is shown as the source writes it, as before: `CloseAsRefunded(7, "charged twice")`. A list is its items in brackets. A value that holds a secret is shown as `hidden`: the approval kept `<redacted>` in its place, never the text.

The same writing is used wherever a person meets the call: the list, the page after a decision, and the sentences that name it ("Approved `CheckAccount(1)`. The request now asks for `SendMoney(1)`…"). It is one function, `corvid_runtime::approval_call::call_text`, and `corvid serve` and a built server both call it. A program reading `GET /__approvals` still gets each request's `arguments` as JSON.

A request asked under a minute ago reads "asked by Hana just now", where it read "0 seconds ago". After a minute it reads "2 minutes ago" as before.

Already true before this change, and now held on a built server too: a browser that opens `/__approvals` with nobody signed in is sent to sign in (`303` to `/auth/<provider>/login?next=%2F__approvals`) and comes back to the list.

Still not built: the approver is not told that something waits, and the list cannot be placed on the author's own page. Both are designed in `docs/proposals/approver-page.md` and on the readiness list as item 253. A form posted to a *route* that waits for approval is still shown the `202` receipt as JSON (item 252); an action's form is shown **Sent for approval**.
