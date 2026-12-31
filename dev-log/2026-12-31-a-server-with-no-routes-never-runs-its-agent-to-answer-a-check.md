# A server with no routes never runs its agent to answer a check

## What it is

Two review findings on one cause. A built server asks its handler whether it is ready (`CORVID_READY_CHECK`) and, once at start, for its priced contract (`CORVID_CONTRACT_CHECK`). A route runner answers both in `corvid_route_select`. A program with no routes and no actions is built as its plain entry program, which never reached either answer, so it ran the entry agent: on every `/readyz`, and at start, where its output was taken for the contract and its failure stopped the server.

A server-entry build now marks its entry program with one call, `corvid_answer_server_checks()`, emitted in `main` once the runtime is built and before the arguments are read. It answers the ready check through the same function a route runner uses (`ready_with`, with nobody signing in and nothing held for approval) and the contract check through `contract_check_exports::answer_when_asked`, building the runtime first when the program asks no model. Any other build emits no call.

## Decisions

- **The entry program answers, not the server.** The server shells out for both checks and does not link the runtime; answering in the server would be a second copy of the store check and of the pricing.
- **A build mark, as for tests and settings.** The call is in the code a server-entry build makes, so no plain program answers a server's question because its environment sets a variable.
- **Only the built server is tested.** `corvid serve` refuses a program with no `server` block or action, so there is nothing on the interpreter's side to compare; the built server serves it for the requests it has always run.

## Tested

On macOS: the new `a_server_with_no_routes_answers_its_checks_without_running_its_agent`, which failed before the fix (the server stopped at start); `a_built_server_serves_the_application_contract` (2 tests); `build_server` (6 tests); `a_built_server_is_ready_only_when_its_stores_answer` (2 tests); `cargo check --workspace --all-targets`.

## Not tested

- A `/readyz` failure for such a server whose data directory does not answer; the route runner's test holds the shared check.
- Linux and Windows, until the pull request's run.
