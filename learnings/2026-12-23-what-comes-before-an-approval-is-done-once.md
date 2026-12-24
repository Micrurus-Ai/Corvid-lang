# What comes before an approval is done once

On `corvid serve`, a request held for approval no longer does again, on each approval, what it did before its `approve`.

Each approval still runs the held request from its start. But the request now has a record, kept beside it in the data directory. Every read and write of the program's tables, every tool call and every model call is written to the record as it finishes. On an approval's run, everything up to the step just approved is served from the record instead of being done. After that step the work runs, and is recorded too.

So in

```corvid-fragment
agent pay_out(id: Int) -> String:
    asked = Ledger.add("asked for " + id.to_string())
    approve CheckAccount(id)
    checked = Ledger.add("checked " + id.to_string())
    approve SendMoney(id)
    paid = Ledger.add("paid " + id.to_string())
    return "paid " + id.to_string()
```

each row is written once: three rows after both approvals. Before, it was six. A model asked before an `approve` is asked once and charged once, and the reviewer approves the answer that is then used.

A read of a table the request writes is served too, not run again: run again, it would see the request's own write (`Ledger.all().count()` would read 1 where it read 0), and the request would take another path than the one the reviewer was shown. A read of a table the request never writes still runs fresh, because it is the request's check: if the data changed since the reviewer looked, the request reaches its `approve` with other values and is refused with `409 approval_changed`, or no longer needs the approval, as before.

If the program changed while the request waited, and the request would now make a call before an approved step that the record does not hold, nothing is run. The reviewer is answered `409 work_before_approval_changed`, naming the call, and the approval stays pending until someone denies it.

A request held by an earlier release has no record and runs from its start, as before. A built server still runs that work again; its half is next.
