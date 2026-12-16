### Queueing an approval and holding its request live in the runtime

**Why.** A built server is to serve approvals (issue #662), and the design is one queue, one held-request store and one format for both servers, so a request held by one can be approved by the other (`docs/proposals/native-callers.md`, "Approvals in a built server"). Three pieces of that lived in `corvid-cli`, where a built server's runner cannot reach them. They move first, with `corvid serve` unchanged.

**What changed.** Three extractions, one commit each, no behavior change:
- `corvid_runtime::queue_approver`: the approver that writes a pending approval to the queue and stops the run (`QueueApprover`). The file moved whole from `corvid-cli/src/serve_approval.rs`.
- `corvid_runtime::approval_answers`: the body of the `202` a queued request gets, the address it names to poll, and the body of `403 approval_required`. `serve_cmd/reply.rs` calls them.
- `corvid_runtime::held_requests`: the store (`held_requests.sqlite`), its file name, what cannot be held (`unstorable`) and the start-up check (`unholdable_entry_points`). `serve_cmd/held_requests.rs` keeps what is the interpreter's: turning its values into the stored JSON and back, and the in-memory form used without a data directory.

**Three tiers.** The backend's queue and held store are now reachable by any server. The interface and an assistant are answered the same `202` whichever server queued the approval, because there is one copy of it.

**Proof.** Serve's tests pass unchanged: `serve_held_requests`, `serve_approver_page`, `serve_approval_as_shown`, `serve_approval_arguments`, `the_requester_can_read_their_own_approval`, `a_route_and_an_approval_refuse_alike`. New unit tests in the runtime: a held request written by one opening of the store is read by another, and the queued answer names its address.

**Filed.** Two server processes on one data directory can both run an approved request (issue #666), found while writing the design.
