### A held request runs for one decision only, and `/readyz` checks the stores

**Found.** While comparing the old `corvid/local-workspace-2026-11-21` snapshot with `main`, at the owner's request. The snapshot refused a queue transition that changed no row and had a `/readyz` that asked its stores; `main` had neither.

**The race.** Approving runs the held request before the queue records the decision, on purpose: a request that fails stays pending and can be approved again. Nothing held the approval in between. Two approvals of the same request arriving together both found it pending and both ran it, so an approved refund could be paid twice. A denial could also land while an approval was running the request, leaving it both denied and done. The second queue write changed no row, wrote an audit entry for a transition that did not happen, and reported success.

**What changed.**

- A reviewer's decision claims its approval first and holds the claim until the decision is recorded. A second approval or a denial meanwhile answers `409 decision_in_progress`. The claim is dropped when the decision ends, however it ends.
- The queue's transition fails when it changes no row ("no longer pending"), with nothing audited.
- `/readyz` asks the approval queue, and the sign-in store when the program has one. It answers 503 `not_ready` when either does not answer, with the reason in the server's log and not in the response. `/healthz` still says only that the process is up.

**Decisions.**

- *Considered: record the decision first, then run.* That is what the snapshot did, and what `main` moved away from: a failed run then left the approval approved and the request gone.
- *Considered: a `running` status in the queue.* It would cover two servers on one data directory, and needs an answer for a server that dies mid-run, when nobody knows whether the request ran. Filed; the in-process claim covers one server, which is how `corvid serve` is run today.

**Three tiers.** Backend: one approval, one run. Frontend: a reviewer who double-clicks sees one result and one "in progress", not two runs. AI: an assistant's approved action cannot be run twice by a retried approval call.

**Not covered, filed on the roadmap.** Two `corvid serve` processes sharing one data directory can still both run a request; the second's queue write now fails loudly, which keeps the record right but cannot undo the run.

**Proof.** `a_held_request_runs_for_one_decision_only` starts an approval whose request takes over two seconds, then sends a second approval and a denial: both are `409 decision_in_progress`, the first answers 200 with the result, and a later approval is refused as already decided. Run with the claim switched off, the second approval answered 200 with the result: the request ran twice. The served-action, smoke and activity suites pass (56), and the runtime's approval tests (40). The claim itself has a unit test.

**Not checked.** A store that does not answer: `/readyz`'s 503 was not produced in a test. The queue's refusal of a write that changes no row needs two processes to reach and has no test.
