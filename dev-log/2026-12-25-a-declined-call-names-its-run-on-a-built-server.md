# A declined call names its run on a built server

The built server's half of [a declined call records why in its run](2026-12-25-a-declined-call-records-why-in-its-run.md) (#1353). An assistant's held call can be declined, confirmed too late, or ended when its grant is revoked, and a grant can be made or revoked. On a built server each of these is answered by a runner of its own, which recorded the events in its run. That run lacked the request it answered, and the answer did not name it. Now the run starts with `route.request`, and the answer names the run in `Corvid-Run`, as `corvid serve` does.

## What changed

- **One way to record a request that is not a route's run.** `route_runner_exports::record_in_its_run(method, route, traces)` records the request first (`method` and the route as declared, with `{id}` and not the id, which the events carry), then each event, and tells the server the run's id. A request with nothing to record leaves no run. The confirmation runner (`told`) and the grant runner (`answered`) both call it, with `POST /__confirmations/{id}/decline` or `/confirm`, `POST /__delegations`, or `DELETE /__delegations/{id}`.
- **The server names what a runner announced.** `answer_output`, through which the server answers every runner that is not a route (sign-in, approvals, grants, the activity feed, an assistant's request), now names the run the runner announced in `Corvid-Run`. Only route runs announced a run before, so no other answer changes.

## Tested

- `a_declined_call_records_why_in_its_run`, with `BUILT_RUNS_WITHOUT_THEIR_REQUEST` removed, now compares the built server's answers and runs with `corvid serve`'s whole. Before this change the built server's answers named no run and its runs lacked their request, so the whole comparison fails without it.
- The suites of every other runner answer: `a_confirmed_call_records_its_confirmation_in_its_run`, `a_person_makes_and_revokes_a_grant_alike_on_both_servers`, `a_route_and_an_approval_refuse_alike`, `an_assistant_reaches_the_same_tools_on_both_servers`, `an_assistants_cost_and_reason_are_recorded_alike_on_both_servers`, `a_built_server_answers_approvals_for_a_program_that_holds_none`, `the_requester_can_read_their_own_approval`, `signed_out_browser_goes_to_sign_in`, `every_ended_run_is_charged_to_its_activity` and `native_routes`. The pull request says how they ran.

## Not tested

- A built server whose program keeps no traces: there the runners record nothing and announce no run, as before, and no test reads that case for these four routes.
