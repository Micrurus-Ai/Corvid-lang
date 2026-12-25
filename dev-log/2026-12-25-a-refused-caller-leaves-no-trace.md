# A refused caller leaves no trace on a built server

Readiness item 403, found by Desktop from reading the code; confirmed here by a test first.

## What was wrong

On a built server, each request runs in its own process.

1. The runtime opens the request's trace as it starts.
2. The route runner checks the caller against the route's `requires`.
3. Only after that does it announce the run with `route.request`.

A caller the check refused ended the process in step 2, unmarked. So the process left a trace file holding no request, where `corvid serve` leaves none. The traces directory holds runs alone, and a reader of it met a run of nothing.

## What changed

`corvid_route_select` marks the process "not a run" just before the caller is checked, and clears the mark (`state::a_run_after_all`) once the caller is let through, right before the run is announced. A refused caller's process then leaves no trace and sends nothing to a declared collector, as a process answering its server's start-up check already does.

The mark is not set inside the shared refusal function. That function also answers the approval, delegation and activity endpoints, whose trace this change has no evidence about.

Every other place that sets the mark ends the process at once, except a refused webhook delivery's, which comes after the run is announced. So clearing the mark cannot undo one of theirs.

## Tests

- **New: `crates/corvid-cli/tests/a_refused_caller_leaves_the_same_trace_on_both_servers.rs`.**
  - What it does: calls an action that `requires` a permission, with nobody signed in, on `corvid serve` and on the built server. It compares the status and the traces each left, and checks that no trace lacks its request.
  - Before the fix: it failed. Both answered 401; `corvid serve` left no trace, and the built server left one with no request in it.
  - After the fix: it passes.
- **Ran and passed:**
  - `serve_request_traces`
  - `a_person_makes_and_revokes_a_grant_alike_on_both_servers`
  - `a_route_and_an_approval_refuse_alike`
- **Not tested:**
  - A grant an assistant presents that is refused, on either server.
  - The approval, delegation and activity endpoints' refusals.

No answer under `corvid serve` changed.
