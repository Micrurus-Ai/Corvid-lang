# Several approvals in one request

Market readiness, item 71. Status: decided; slice 1 built.

## The problem

A request can reach more than one `approve`. A refund that also writes to the customer, a deployment that needs a change approval and then a release approval, a payment run that asks for each payment in turn:

```corvid
agent two_steps(id: Int) -> String:
    approve First(id)
    approve Second(id)
    return "both steps ran"

server desk:
    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/two" body Ask -> json String requires authenticated:
        return two_steps(body.id)
```

What each way of running it does today (2026-12-21, before this work):

| Where | What happens |
|---|---|
| `corvid serve` | The request stops at `approve First(4)`: `202`, queued and held. A reviewer approves it. The held request runs again from its start, under an approver that says yes to `First(4)` once and to nothing else. It reaches `approve Second(4)`, which is refused. The reviewer is answered `409 approval_changed`: "it was approved as `First(4)` and now asks for `Second(4)`, which nobody was shown". The approval stays pending, and the only way out is to deny it. The request can never complete. Before item 68 the re-run answered yes to `Second(4)` with nobody shown it. |
| A built server (`corvid build --target=server`) | The same, through the same runtime code (`approval_decisions::approve`): the runner's held run refuses `Second(4)`, and the reviewer gets the same `409`. |
| `corvid run` | Each `approve` is asked at the terminal in turn. Two answers of yes run the program to its end; a no stops it at that `approve`. This already works and does not change. |
| `corvid test` | `approvals: approve all` answers yes to both, `approvals: deny all` stops at the first, and `assert two_steps(4) stops at First` holds it. This already works and does not change. |

So the two servers, the only places a person other than the caller decides, cannot run a request that has two approvals. The one-person tools (`run`, `test`) can.

## The design

No new syntax. The program above runs as written.

**Each `approve` a request reaches is a step, shown to a reviewer in turn.** The request is held between steps.

1. The request reaches `approve First(4)`. It is queued as approval A1 and held, and the caller is answered `202` with A1's address to poll. This is today's behaviour.
2. A reviewer approves A1. The held request runs again from its start, under an approver that says yes to `First(4)`, once. It reaches `approve Second(4)`, a call nobody has been shown. The run stops there, before anything after `Second(4)` runs, and:
   - `Second(4)` is queued as approval A2, which *follows* A1, with the same policy (`role`, `risk`, `data`, cost limit, `irreversible`) and its own expiry, counted from now;
   - the held request is held for A2;
   - A1 is recorded as approved, by this reviewer, and its held request is dropped;
   - the reviewer is answered `202`, with what was approved and what the request now waits for:
     ```json
     {"status": "approved", "id": "A1",
      "detail": "Approved `First(4)`. The request now asks for `Second(4)`, which waits for a reviewer.",
      "next_approval": {"id": "A2", "action": "Second", "arguments": [4], "poll": "/__approvals/A2"}}
     ```
3. A2 is listed on `/__approvals` like any other approval. A reviewer approves it. The held request runs again from its start, under an approver that says yes to `First(4)` and then `Second(4)`, each once, in that order. `First(4)` is not asked again: A1 approved it, and the approver reads that from the queue. The request runs to its end, A2 is recorded as approved, and the reviewer is answered `200` with the result, as for one approval.

**The steps already approved are read from the approval queue, not copied.** A2's record says it follows A1 (a new table, `approval_steps`, in the queue's own store). Approving A2 walks back through the steps and takes each one's action and arguments as the queue stored them. Every step must read `approved`; one that does not (it was denied, or closed while a server stopped) refuses the run with `409 earlier_step_not_approved`. So there is one record of what was approved, which both servers read, and nothing in the held request can widen it.

**Data that changed between steps is refused, as for one step.** On A2's run, if `First` is now reached with other arguments, the run stops and the reviewer is told `409 approval_changed`, naming the step: "it was approved as `First(4)` and now asks for `First(5)`, which nobody was shown". The approval stays pending to be denied, and the person sends the request again. Item 68's rule, applied to every step.

**A step reached the same way twice is two steps.** `approve Pay(1)` twice in a row asks twice: two approvals, one after the other. Item 68 refused a second identical `approve` as "approved once", because a second step could not be shown to anyone. Now it can be, so it is. A loop that asks once per item asks one at a time; approving a batch at once is not built (see "Not in this work").

**Separation of duties.** Every step is an approval of the request's requester. The queue's own rule, that a person never decides an approval they requested, is checked on each step, before its run and again when it is recorded. The person who asked cannot approve A1, A2 or any later step. Two different reviewers for two steps (a four-eyes rule across steps) is a policy with more than one reasonable answer, so under "No hidden defaults" it would be declared, never assumed; it is not offered in this slice, and the same reviewer may approve each step.

**A denial ends the request.** Denying A2 records A2 as denied and drops the held request. Nothing after `approve Second(4)` runs. What the program does *between* `approve First` and `approve Second` ran when A1 was approved: that is what A1's reviewer approved, and the compiler's rule (a dangerous call must come after an `approve`) already places such work after the approval that covers it. The person's page says `First` was approved and `Second` was not.

**Each re-run starts from the beginning.** This is today's rule for one approval, and it holds for each step: what comes before an `approve` runs again on each approval's run. A request should do its reading and checking before its approvals and its changes after them, as the book already shows. A held run that resumes where it stopped, so nothing runs twice, is filed (readiness 247).

**Expiry.** Each step has its policy's `expires_ms`, counted from when that step was queued. A2 expiring closes the request as expired; the steps before it stay approved, and their record says so.

**The person who asked.** They poll the address they were given, A1's. Their view of A1, while later steps exist, is the request's: `status`, `action` and `ran` are those of the last step, and `steps` lists each one in order:

```json
{"id": "A1", "action": "Second", "status": "pending", "ran": "no",
 "steps": [{"id": "A1", "action": "First", "status": "approved"},
           {"id": "A2", "action": "Second", "status": "pending"}]}
```

Their page says, in words: "First was approved. Second is waiting for someone to approve it." Once the last step runs, the view has its result, as today. A request with one approval reads exactly as before: no `steps`.

**A reviewer** reading A1 sees A1's own record and `next_approval: "A2"`; reading A2, `follows: "A1"`. The list shows A2 as `Second(4)` with who asked and when it expires.

**Trace and replay.** Each step's run is a run of its own. A step that stops for the next approval ends the way a request that is queued ends: its trace has the `approve` asked and no decision, because none was made yet. The final run's trace has each step's decision, answered by the approver from the queue's record, so replaying it gives the same decisions in the same order. The audit trail is the queue's: each step's `created` and `approved` or `denied` events, under its own id.

## Use all three tiers

- **Backend.** The queue knows every step and who decided it; the held request moves from step to step; both servers decide from one copy of this in `corvid-runtime`.
- **Interface.** The reviewer's page lists each step as it comes, and after approving A1 says what the request now waits for. The person's page says which steps are approved and which waits. Neither page needed new code from the author.
- **AI.** An assistant that calls an action behind `@approval` gets the same `202` and polls the same address. It reads `steps` as typed state, so it can tell its user "the refund is approved; the letter to the customer now waits for a manager" without scraping a page. What an assistant may call is still what the source declares; nothing here exposes a step to it that the action did not.

## Alternatives considered

- **Ask for every approval at the first `approve`.** A reviewer would approve `First(4)` and `Second(4)` together. But `Second`'s arguments are known only when the program reaches it, after `First` and whatever lies between: a dry run to find them would run the work between, or guess. A reviewer would be shown a guess. Refused under "Built for the hardest work": a reviewer is shown exactly what will run.
- **Refuse a second `approve` at compile time.** Simple, and honest about today. But a program with two real decisions (change approval then release approval; refund then notice) would have to be split into two requests with state between them that the author keeps by hand, which is the work this language exists to remove. And a loop or a call to another agent can reach an `approve` more than once in ways a compile-time count cannot see without refusing good programs.
- **Hold all steps under one approval id that changes what it asks.** One address for the person, but a pending approval's meaning would change under the reviewer (item 68 rejected this for changed arguments), and the audit record of who approved what would be one row for two decisions.
- **One at a time, each step its own approval (chosen).** Each reviewer sees exactly the call that will run; each decision has its own record; the existing rules (one decision at a time, expiry, the requester never decides, changed data refused) apply to every step unchanged.

## Stability

No program changes meaning except one that could not complete before: a request with a second `approve` used to answer the reviewer `409 approval_changed` and could only be denied; it now goes on to the next step. A request with one `approve` answers exactly as before, and its views gain no fields: `steps`, `next_approval` and `follows` appear only when there are steps. The approval queue gains a table, `approval_steps`; a store written by an earlier release reads as before, its approvals with no steps. A held run's line from runner to child gains fields with defaults. Release notes, under "what a correct program sees": "A request that reaches more than one `approve` now asks for each in turn, where it was refused at the second."

## Native code

The logic is in `corvid-runtime`, which both servers call:

- `granted_approval::GrantedApprover` takes the steps already approved and this one, in order, and reports the next `approve` the run reached (`next_step`).
- `approval_decisions::approve` reads the steps from the queue, runs, and on a next step queues it, moves the held request and records this step, through `DecisionServer`, which gains one method, `hold_for_next(from, to)`.
- `approval_queue` gains `queue_next_step`, `follows` and `followed_by`.
- A built server's runner passes the steps to its held run in `HeldRun` and reads back what the approver saw in `GrantSeen`; the child's approver is the same `GrantedApprover`.

`corvid serve` runs the held request in the interpreter and a built server in its runner's child run; neither has code of its own for steps.

## Slices

1. **Steps on both servers** (this work): the design above, on `corvid serve` and a built server, with one test that runs the same two-step request on both and compares every answer, and a denial of the second step leaving no effect.
2. **A four-eyes rule across steps**, declared in `@approval` (for example `each step: a different reviewer`), with omission keeping today's rule only if the policy is declared optional by name; to be proposed.
3. **A held run that resumes**, so what comes before an `approve` does not run again on each step's run (readiness 247).

## Not in this work

- Approving several steps at once, or a batch from a loop.
- A step with a policy of its own (another role for `Second`): every step takes the entry point's `@approval`.
- Telling a reviewer that a new step waits (the approver is not told of any approval yet; see the book).
