# An assistant runs an action on a built server

Slice 3 of [built servers serve assistants](../docs/proposals/built-servers-serve-assistants.md), as revised in #1206. Part of readiness item 294.

**What.** On a built server, a `tools/call` that the `assistants:` line and any grant both mark `allow` now runs at once, as under `corvid serve`. It works in three steps:

1. The runner that answers `/mcp` ends with a new exit status, `RUN_ACTION_EXIT`, and prints the action, the input the assistant sent and the JSON-RPC id.
2. The server runs that action's own route, `POST /actions/<name>`, through `handle_app`. It sends the caller's own `Cookie`, `X-CSRF-Token` and `Authorization` headers and nothing else from the request, and marks the request with an extension (`AssistantCall`) that no client can set.
3. The server hands the action's status and body back to the runner, which answers with `assistant_answers::tool_result`.

The action's run records the call as the assistant's: the history entry's `requested_by`, and the `action` trace's `surface: "assistant"` and `mode: "allow"`. A refusal of the caller, which exits with status 4 or 5, is marked `CallerRefused` and passed on as it is, as `corvid serve` passes it.

**Decided.**

- **Running the action's route.** The call goes through the action's own route, not through a held run (#1206). It gets the action's `requires`, its input refusals, its history entry, its trace and an `approve` inside it from the code that gives a page's call these, so nothing is written twice for the assistant.
- **The `handle_app` cycle.** `assistant_answer` is a plain function that returns a boxed future. `handle_app` calls it and it calls `handle_app`, and the compiler cannot work out the type of a future that contains itself.
- **The live socket's precedent.** The live socket already runs an action's route by calling `handle_app` with a mark only the server sets (`LiveCall`). The assistant's call is built the same way.

**Tested.** `an_assistant_reaches_the_same_tools_on_both_servers` was renamed from `an_assistant_lists_the_same_tools_on_both_servers` and widened to 22 calls, compared whole between the two servers:
- a session's and a grant's `allow` calls, answered `done` with the result;
- a refused input, answered as a tool error;
- no arguments;
- an `approve` inside, answered `approval_required`;
- a call without a CSRF token, refused as it is (`403`).

It also checks that the person's history records the same calls on both servers, each as the assistant's, with the grant where there is one. A call at `confirm` is held under `corvid serve` and answers `501 confirmations_not_built` on the built server. Before this change the built server answered every listed call `501`, so the comparison fails on the old code.

Also run after the change: `native_routes`, `a_person_makes_and_revokes_a_grant_alike_on_both_servers`, the library tests of `corvid-runtime` and `corvid-driver`, and `cargo check --workspace --all-targets`.

**Not tested.**
- The traces themselves: the test program records none. The trace comes from the code that writes a grant's assistant call, which the grants test reads.
- A refusal of the caller in the moment between the runner's check and the action's own check. It is answered as it is by the `CallerRefused` path, but no test makes that moment happen.
- An action that answers a stream, through `/mcp`.
- Windows: CI's Windows job runs the test.
