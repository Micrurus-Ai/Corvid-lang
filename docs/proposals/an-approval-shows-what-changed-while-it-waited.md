# An approval shows what changed while it waited

**Status:** proposed 2026-12-30, approved by the owner 2026-12-31, to be built after the launch. Nothing here is built. It adds a status an approval can have, which programs read, so [the stability promise](../stability.md) asked for that approval first. Market readiness item 1163, found by an AI tester of the third round.

## The problem

A helper asks to cancel a shift. The reviewer's page shows `CancelShift(3, "Van round", 1)`: one volunteer would be dropped. Before anyone decides, a second person signs up.

- **The reviewer approves.** The request runs again, reaches `approve` with 2 volunteers where 1 was shown, and stops. Nothing was done, which is right. The answer is `409 approval_changed`: "Deny this approval and ask the person to send the request again."
- **The helper has already asked again.** It changed nothing: the same request joins the one that waits, with the old values. The reviewer's list still says 1.

So nobody can move it. The reviewer must deny a request they agree with, and the helper must ask a third time.

Joining is not the fault. A server joins before it runs anything, so that a request asked twice does not repeat the work before its `approve`. It cannot know then that a value has changed. The server finds that out in one place, when the approved request runs, and there it holds the new values and drops them.

## The design

**When an approved request asks for the same thing with other values, the new values take the old ones' place in the queue.** Nobody has to deny it or ask again.

1. The reviewer approves `CancelShift(3, "Van round", 1)`.
2. The request runs and reaches `CancelShift(3, "Van round", 2)`. As today, it stops there and nothing past the `approve` is done.
3. The old approval ends with the status `changed`. A new one is queued with the new values, for the same request, person, reviewers and rules, and its time to expire starts again.
4. The reviewer is shown both, and decides afresh:

> **This changed while it waited, so nothing was done.**
> It asked for `CancelShift(3, "Van round", 1)`. It now asks for `CancelShift(3, "Van round", 2)`.
> [Look at the new request]

The answer to a program stays `409` with `approval_changed`, and gains `next_approval`, the new approval's id. That key exists: a request with several steps answers with it.

The person who asked follows the old id and reads `changed` with `next_approval`. Their activity stays one entry, waiting for a reviewer. Asking again joins the new approval.

### What does not change

- **Nobody approves what they were not shown.** The new values wait for a decision of their own, by a reviewer who may be the same person.
- **Work before the `approve` is not repeated.** The request keeps the record of what it did, as it does when a next step is queued.
- **Another action is not a change of values.** A request that now reaches a different `approve`, or did different work before it, is refused as today, and a reviewer denies it.
- **The old approval keeps its record:** what was shown, who pressed Approve and when, and what it was replaced by.

### In the source

Nothing is written. No reasonable policy would keep a request that can never be approved.

A value that differs on every run, such as the current time inside an `approve`, never settles. It cannot be approved today either. After three changes in a row the page says so: "`CancelShift` asks for something else each time it runs; its third value changes." The program's author can act on that.

## Alternatives

- **Change the values of the waiting approval in place.** One id, and no new status. But a reviewer whose page was open before the change would approve values they had not seen, unless every decision also carried what it was shown. A new id makes that impossible instead of checked.
- **Run the request again when it is asked again,** to see its values. It would repeat the work before the `approve`, such as a paid model call, each time an impatient person presses the button.
- **Put the old one out of date when the person asks again.** The server cannot tell a request whose facts changed from one asked twice.
- **Watch the rows that the values came from.** It would show the change at once. It needs the compiler to follow every value of an `approve` back to its rows, and can be added to this later.

## Scope

In: both servers, the approvals page, the requester's page and `poll`, the audit, a call held by an assistant, and a request with several steps, where a changed step takes that step's place and earlier steps stay approved.

Out: showing a change before anyone decides.

An older release that shares the approvals file does not know the status `changed`. It must show the entry as closed and never as waiting; the build checks that against the last release.

## How it will be proved

One program on both servers: ask, change the row, approve, read the new values on the page, approve again, and see the action run once. Then the same with the person asking again in between, with two reviewers at once, with a request of two steps, and with a value that never settles.

## What the owner decided

May an approval have the new status `changed`, as a call may have `returned` since 30 December? Answered 2026-12-31: yes, after the launch. Until then, today's behaviour is safe, and says what to do.
