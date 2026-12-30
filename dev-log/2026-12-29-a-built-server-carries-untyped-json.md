# A built server's routes and jobs carry untyped JSON

Readiness 768, in part. Since #1592 and #1600, a built program sends and reads a `JsonValue` as the JSON itself in std:json, its database's rows, a prompt, its own tool and a connector. A built server's route and a built job runner still refused one ("its answer, `JsonValue`, has no native JSON form"), where `corvid serve` and the interpreter's job executor pass it through.

**What changed.**
- **Routes and jobs.** One pair of rules in `public_json.rs`: `native_edge_answer_type`, for what a built program sends across its edge (a route's answer, stream items or JSON body, a job's result), and `native_edge_input_type`, for what it reads (a job's arguments). Each is the rule it replaces, plus a `JsonValue`. The route runner and the job runner both ask them.
- **Traces.** A trace records a `JsonValue` as the JSON it holds, as the interpreter records it (`native_recorded_value_type`). Before, a route handler taking one was refused while recording its arguments.
- **No new codec work.** The shared codec has read and written a `JsonValue` since #1591.

**Still refused, by name.**
- An action that takes or answers a `JsonValue`. Its form, its contract and its assistant tool are their own work.
- A table column of one, which needs storage, migrations and queries.

Both stay open on 768.

**One source.** The route runner and the job runner ask the same two rules, which are the shared `Decodable` check with `json_values` on. Nothing new decides what a `JsonValue` looks like: the shared codec writes it, as it does for `corvid serve`.

**Alternatives.** Turning `json_values` on in `native_public_json_type` and `native_json_encodable_type` themselves (rejected: about a dozen other callers ask them, including forms, actions, prompt functions and `from_json`, and each needs its own proof). A rule per caller (rejected: a route's answer and a job's result are the same edge, and two rules would drift).

**Tested (macOS).**
- New: `a_route_carries_untyped_json_alike_on_both_servers` and `a_job_takes_and_answers_untyped_json_alike_on_both_engines`. The job test fails without the job runner's change (the built runner lists the agent as unsupported). Without the route runner's change the built server does not build ("its answer, `JsonValue`, has no native JSON form"), seen by hand.
- Also passed:
  - corvid-codegen-cl lib 88 and parity 499.
  - corvid-driver lib 378 and the tour catalog 6.
  - From corvid-cli: `a_json_route_that_returns_an_error_answers_its_status` 1, `native_routes` 29, `native_route_recorded_answers` 1, `native_route_calc_rules` 1, `native_jobs` 7, `jobs` 18, `serve_public_json` 5, `a_job_runs_the_agent_its_schedule_names` 2, `a_jobs_trace_names_its_program` 1 and `built_server_live` 2.
- `cargo check --workspace --all-targets` is clean, and the launch check passes every gate.

**Not tested.** Linux and Windows locally (CI runs them). A route that streams `JsonValue` items has no test of its own; it asks the same rule as a route's answer.
