# What comes before an approval is done once

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

**A request held for approval does what comes before its `approve` once, on `corvid serve`.** The owner approved this change in writing on 2026-12-23 ([the proposal](../proposals/an-approval-step-runs-once-and-names-who-may-approve.md)).

- **Before:** each approval ran the request again from its start. A table write, a message or a model call before an `approve` happened again on each approval, and was charged again. A model's new answer, or a read that now saw the request's own earlier write, could make the approval fail with `409 approval_changed`.
- **Now:** every read and write of your tables, every tool call and every model call the request makes is recorded as it finishes, beside the held request in the data directory. Each approval's run is served everything up to the step just approved from that record, so none of it happens again and nothing is charged twice. A read of a table the request never writes still runs fresh, so data that changed since the reviewer looked is still refused with `409 approval_changed`. The work after that step runs, and is recorded too, so a run that fails partway repeats only what did not finish when it is approved again.
- **New refusal:** if the program changed while the request waited, and the request would now do something different before an approved step, it does not run. The reviewer is answered `409 work_before_approval_changed`, naming the call, and the approval stays pending until someone denies it.
- A request held by an earlier release has no record, and runs from its start as it did then.

**What to do:** nothing. A program that read and checked before its approvals and made its changes after them does the same work. One that wrote before an approval now writes once.

## What did not change

A server built with `corvid build --target=server` still runs what comes before each `approve` again on each approval. Its half is being built.
