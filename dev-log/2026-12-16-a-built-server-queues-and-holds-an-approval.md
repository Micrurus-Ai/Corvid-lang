### A built server queues an approval and holds its request

**Why.** A built server refused every program with `@approval` at build (issue #662). This is the runner's half of serving them: reaching `approve`, queueing, holding and answering `202`. Deciding comes next, and this does not merge before it: a server that queued approvals it could not answer for at `/__approvals` would name an address it does not serve.

**What changed.**
- The runner's table carries a route's `@approval` policy and its handler's name.
- For such a route, the compiled entry keeps each of the handler's arguments as the public JSON of its type, after decoding it and before the handler runs (`corvid_route_hold_argument`).
- A compiled `approve` reached while serving a route's request is decided as `corvid serve` decides it: by `queue_approver::QueueApprover` for the verified caller, into `approvals.sqlite` in the data directory. The request is held through `held_requests::HeldRequestStore` and the caller is answered through `approval_answers`, with the `Location` to poll. It no longer ends the run with a trap.
- The file name of the approval queue is `approval_queue::approval_store_in`, which `corvid serve` now calls.
- An action behind `@approval` waits the same way. Its call's activity entry names the approval as pending and its execution stays pending, as `corvid serve` records it, so the person reads the call as waiting whichever server took it.
- Refused at build, by name: an entry whose handler takes a `Secret` or an upload (`held_requests::unholdable_entry_points`, the check `corvid serve` makes at start), and a route behind `@approval` that answers a stream.

**A fault that lifting the refusal alone would have opened.** A compiled `approve` uses the approver a command-line program uses, which asks on standard input. A runner's standard input is the request, so with only the build refusal lifted the approver would have read the request's body as its answer. Nothing could reach this before, because every route that can reach `approve` was refused at build. A route's request is never asked on standard input.

**Three tiers.** One queue and one held form: the test has a built server queue a request and `corvid serve` approve and run it, with the caller, a path field and a body field all read back from what native code held.

**Proof.** `a_built_server_queues_an_approval_and_holds_its_request_as_corvid_serve_does` in `crates/corvid-cli/tests/native_routes.rs`: the same `202` from both servers, one queue record apart from the ids and times, and the request held by the built server approved under `corvid serve` with the answer the request would have given. The same for an action, whose two activity entries, one per server, are equal apart from ids and times.
