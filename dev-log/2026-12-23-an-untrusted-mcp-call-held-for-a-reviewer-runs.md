# An untrusted MCP call held for a reviewer runs

A fix to #1250 (readiness item 247), which made `main` red.

**What was wrong.** A call to an untrusted MCP server asks for its own approval, `mcp:<server>:<tool>`. That approval was asked inside the MCP dispatch, after the call had been looked up in the held request's record. On the approval's run, the run was still before its last approved step at the lookup, because that step is the approval this call was about to ask for. The record did not hold the call, since it had never been made, so the run refused it as changed work: `409 work_before_approval_changed`. An untrusted MCP call held for a reviewer could never run. `a_served_action_reaches_its_mcp_servers` failed on `main`, and on the pull requests after it.

**What.** `dispatch_tool` asks for the approval of an untrusted MCP server's call first, in `Runtime::approve_mcp_call`, before it looks the call up. On a held request's run that answers the step, so the lookup comes after it, and the call is made and recorded, or served if an earlier run made it. A denial answers the call's denied result without looking it up, as before. A replay still serves the call from its trace and asks nothing. The MCP dispatch no longer asks itself. This is the only approval the runtime asks for inside a call. The other, `approval_gate`, is the `approve` statement's own.

**Tested.**

- `a_served_action_reaches_its_mcp_servers` failed on `main` with the `409` above, and passes with the fix.
- `an_approval_does_what_comes_before_it_once` (4), `several_approvals_in_one_request` (4) and `serve_held_requests` (4) pass.
- The driver's `held_record` (3) and the runtime's `mcp_integration` (3) pass.

**Not tested.** A built server. It reaches MCP through the same runtime `dispatch_tool`, so it gets the same order; its held run is not bound to a record until its half of 247 lands.
