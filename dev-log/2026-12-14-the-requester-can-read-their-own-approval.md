### The requester can read their own approval

**Why.** A request that needs approval is answered `202` with an address to poll. The person who made the request got `403 insufficient authority` there, before and after the decision, because reading an approval needed the reviewer's permission. The second AI tester (2026-12-13) hit it in its first approval (market readiness item 125). An application had no way to show a person where their own request stands.

**What this change does.**
- `GET /__approvals/<id>` answers the person who made the request with the state of their own request: `id`, `action`, `status`, `created_ms`, `updated_ms`. `status` becomes `approved`, `denied` or `expired` when decided.
- A reviewer still reads the whole record. Anyone else signed in is still refused `403`, and so is a requester asking for an id that does not exist, so an id is never confirmed to someone it does not belong to.
- The new code is its own file, `serve_cmd/approval_reader.rs`. `enforce_route_policy` now sits on `authorized_caller`, which also returns the caller's permissions.
- The Approve chapter shows the requester reading the `poll` address.
- Proposal: `docs/proposals/the-requester-can-read-their-own-approval.md`.

**Decisions.** In the proposal. The two that matter: the requester does not see the arguments, which the program computed and which may hold what the requester never sent; and the requester is identified from the approval's own record, written from the verified session, never from anything the caller sends.

**Using all three tiers.** The backend already recorded who asked; a page can now poll the address its own `202` named. Nothing changes for an assistant.

**Found while doing this, and filed.**
- The result of an approved request reaches only the reviewer who approved it; the requester sees `approved` and not what the request returned. Filed on the readiness list.
- `serve_cmd.rs` is over three thousand lines and holds routing, policy, approvals and more. The new code went in its own file; the split of the rest is an audit candidate, not done here.

**Tested.** `the_requester_can_read_their_own_approval`: the requester reads exactly the five fields, pending and then after an approval and a denial; the arguments are not in it; a reviewer still reads everything; another signed-in person, a signed-out caller, the requester asking for the list, and the requester asking for an unknown id are refused. The approver page, approval arguments, approval-as-shown and held-request suites pass.

**Not tested.** The test was not run against the old code; the old answer is the `403` the tester reported. An expired approval's status was not exercised. The audit record written for a requester's read was not read back.
