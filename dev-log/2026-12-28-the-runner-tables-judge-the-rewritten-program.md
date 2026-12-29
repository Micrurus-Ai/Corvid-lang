# The runner tables judge the program native code lowers

Readiness 422. Before this change, the route table and the job runner's table judged a program before `rewrite_types`. Every rewritten type (`Conflict`, `Response`, `JsonError`, `Ranked`, `Refused`, `RegexMatch`, `TextChunk`, `Failure`, `RouteParams`, `ModelOutputs`) therefore kept a second, `Program`, answer that said "native".

## What changed

- **`route_runner::runner_routes`** judges each action's types on its rewritten agent, and each route's on its rewritten handler: what the handler returns, and its `body` parameter, which is what `lowering::route_main` reads and writes. Names, forms and how an error answers still come from the program as written.
- **`job_runner::runner_table`** judges each job's agent after the rewrite.
- **`type_query.rs`:** the `Program` answers for rewritten types are gone. `TraceId` is the only type the two questions differ on. `NativeTypeQuestion`'s documentation and its unit test say so.

Design and alternatives: `docs/proposals/the-runner-tables-judge-the-rewritten-program.md`.

## Tested

- With the second answers removed and the tables unchanged, `a_json_route_that_returns_an_error_answers_its_status` failed: the build refused the `Result<Move, Conflict<Move>>` route, the gap the item names. With the tables changed, it passes.
- `corvid-codegen-cl --lib`: 85 passed.
- `corvid-driver --lib`: 378 passed.
- corvid-cli test files:
  - `a_json_route_that_returns_an_error_answers_its_status`: 2
  - `a_rule_is_asked_alike_on_both_servers`: 1
  - `a_failed_call_is_shown_where_it_is_written_on_both_engines`: 1
  - `undoing_a_delete_on_a_numbered_table`: 6
  - `built_server_live`: 4
  - `native_routes`: 2
  - `a_route_that_calls_a_connector_answers_alike_on_both_servers`: 1
  - `a_rule_asked_before_storing_answers_the_caller`: 29
  - `native_route_calc_rules`: 2
  - `native_jobs`: 1
  - `a_jobs_trace_names_its_program`: 7
- corvid-driver test files:
  - `ranked_type`: 1
  - `native_table_writes`: 4
  - `text_chunks`: 5
  - `connector_responses`: 6
  - `tables_nearest`: 9
  - `a_jobs_calc_checked_argument_is_refused_alike`: 5

## Not tested

- Windows and Linux locally; CI runs both.
- The many other build tests not named here; CI runs them.
