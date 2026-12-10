### An approval covers what the reviewer was shown, and nothing else

**Why.** Market readiness item 68, found while building the approver's page. Approving a request re-runs it from its start. The re-run ran under an approver that answered yes to every `approve` it reached. Two things followed.
- *Changed data.* A reviewer shown `Refund(1, 10)` approved it. The amount had been changed to 500 since the request was held. The re-run asked for `Refund(1, 500)` and was answered yes: 500 was refunded on an approval of 10.
- *A second `approve`.* A route with two `approve` statements queued the first. Approving it ran the second with no one shown it.

A comment in the code called this "slice MVP assumes a single approve boundary per route". It was an assumption a program could break without any error.

**What changed.**
- The re-run uses `GrantedApprover`: yes to the one call the queue stored, name and arguments, once. Anything else is refused and remembered.
- When the re-run asks for something else, the server answers `409 approval_changed` with both calls in words ("it was approved as `Refund(1, 10)` and now asks for `Refund(1, 500)`, which nobody was shown"). The approval is not recorded as given. It stays pending for a reviewer to deny, the reason is kept on the request, and the person sends the request again, to be shown as it now is.
- When the re-run finishes without reaching the approved call (the ticket was closed meanwhile), its work is done and needed no approval. It is answered `200` with `status: "not_needed"`, the approval is closed with that reason, and the held request is dropped, so it cannot be approved and run a second time.

**Decisions.**
- *Refuse and ask again; do not re-queue in place.* Moving the held request to a new approval with the new arguments was considered. It needs the durable held-request store to change an entry's approval, and it would change what a pending approval means under the reviewer. Refusing matches what already happens when the program changed since a request was held ("deny it, and send the request again").
- *Once means once.* The approved call a second time in one run is refused. The first run stopped at the first `approve`, so nobody approved a second.
- *A route with several `approve` statements is now refused at the second, by name,* where it used to run unseen. Approving a chain step by step is planned work, filed below.
- *A request held before arguments were kept* (#464) has none stored, so any arguments it now asks with differ, and it is refused. It must be denied and sent again. That fails closed, and ends as old requests are decided.
- Three tiers: the reviewer's page and a program both get the refusal in the same words; the requester's `approve` statement is unchanged. Whether an assistant's call that waits for approval re-runs through this same path was not checked here.

**Filed.** Approval of several `approve` statements in one request, each shown to a reviewer in turn (to be added to the list with this slice's tick).

**Proof.** `serve_approval_as_shown`, a real `corvid serve` over a real database:
- arguments changed after the reviewer was shown them: refused, nothing refunded, the approval still pending with the reason, then denied, sent again and approved as shown;
- a second `approve`: refused, naming it;
- a request that no longer needs approval: closed as not needed, its result returned, and not approvable again.

Run against the server code from before the change, all three fail: the refund of 500 is answered `200`, and so is the second `approve`. With the change they pass. `GrantedApprover` has a unit test, and the earlier approval tests pass.

**Not tested here.** A request held by an earlier version with no stored arguments is not tested with an old store file. An assistant's call waiting for approval is not tested under the grant. The full workspace suite was not run locally.
