# An untrusted MCP call is held and approved alike on both servers

Readiness 308. Since #1274, a route or action behind `@approval` may have, as its only approval step, a call to an MCP server that `corvid.toml` does not trust. #1274 left the built server's side of that untested.

## What changed

- `a_route_calls_mcp_servers_alike_on_both_servers` has a second test. A signed-in caller asks a route behind `@approval` whose only step is an untrusted `mcp_call`. The test compares, on `corvid serve` and on the built server:
  - the 202 answer;
  - the reviewer's list, which names `mcp:strangers:search`;
  - the reviewer's approval, after which the call is made once and the request is answered.
- **Found and fixed:** the built server answered that request 500 ("approval queued for review", logged as a handler failure). In a built program, only an `approve` statement answered a queued approval with 202 and held the request. A runtime-owned call that asks for its own approval came back to `corvid_runtime_call` as an error, which stopped the run.
  - The fix: `approval_exports::answered_in_a_request` now holds the rule, "in a served request's first run, a queued approval answers 202 and holds the request, and a refusal answers 403". Both `corvid_approve_sync` and `corvid_runtime_call` call it, so the two cannot drift.

## Tested

- The new test failed before the fix (500 on the built server) and passes after. The existing trusted and refused test in the same file passes.
- The approval and MCP tests pass: `a_served_action_reaches_its_mcp_servers`, `several_approvals_in_one_request`, `an_approval_does_what_comes_before_it_once`, `each_approval_step_names_who_may_decide_it`, `declared_approval_risk` and `serve_approval_as_shown`. The runtime's library tests named `approv` pass (83), and `cargo check --workspace --all-targets` is clean.

## Not tested

- A denied untrusted call on a route behind `@approval`. The denial path is unchanged: the runtime's MCP approval turns a denial into the call's `Err` value on both servers.
