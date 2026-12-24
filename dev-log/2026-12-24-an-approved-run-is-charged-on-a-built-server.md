# An approved run is charged on a built server

The native half of readiness item 363. `corvid serve`'s half is #1283 (Desktop).

## What was wrong

A request that stops at `approve` runs again once a reviewer approves it. A built server runs that run in a child process (`run_held`). The child reported nothing about what it spent, and the server's `DecisionServer` had no `charge_run`, so the entry kept only the first run's cost. An action whose model call comes after its `approve` read $0 on a built server. #1283 gave `charge_run` a default that did nothing so the built server would still compile.

## What changed

- `action_endpoint_exports::this_runs_cost` is the one rule for what a native run spent: `RunCost::of` over the totals of the runtime's usage records. It was the body of `charge`, which now calls it.
- **The child says what it spent.** A held run that is not only a check registers `held_run_exports::say_spent` with `atexit`. As the process ends it writes `corvid-spent: <RunCost>` on standard error. Every end of a native run goes through the C library's `exit` (`process_end`) or the return from `main`, so the line is written whether the run answered, failed, stopped at its next step, or was refused as changed. A call the run serves from the request's record is not in its usage records, so it is not charged again.
- **The deciding runner charges it.** `run_held` reads the line, keeps it out of the log, and holds the cost until `charge_run`, which adds it through `approval_activity::charge_run`. `run` clears any earlier cost first, so a run that ends without saying is charged nothing rather than another run's cost.
- **No server can forget.** `DecisionServer::charge_run` has no default now, as Desktop asked.

## Found and fixed on the way

`BridgeState::corvid_runtime` read a thread-local with `with`. At the end of a process, after the thread's own values are destroyed, that panics, and a panic in an `extern "C"` hook aborts the process. The first version of `say_spent` did exactly that. Every approved run then ended in an abort, and a built server answered every approval 500. `an_approval_does_what_comes_before_it_once` caught it. `corvid_runtime` now reads the thread-local with `try_with` and falls back to the process's runtime. No arm is running at that point, so the fallback is right.

## Tested

- `every_ended_run_is_charged_to_its_activity::a_run_an_approval_releases_is_charged_to_its_entry` now runs on `corvid serve` and on a built server:
  - a model call after the approval is charged when the approved run makes it;
  - a model call before the approval is charged once;
  - a denied request is charged only its first run.
  
  With the built server's `charge_run` charging nothing, it failed: the built server's first entry read $0.00, where $0.0042 was expected.
- Every `corvid-cli` test file that starts a built server and approves or reads a cost passes: 15 files, 37 tests (`a_built_server_answers_approvals_for_a_program_that_holds_none`, `a_built_server_can_be_told_to_keep_nothing`, `a_built_server_is_ready_only_when_its_stores_answer`, `a_built_server_says_which_methods_a_path_allows`, `a_path_reaches_the_same_route_on_both_servers`, `a_request_asked_twice_waits_once`, `a_route_calls_mcp_servers_alike_on_both_servers`, `an_approval_does_what_comes_before_it_once`, `an_approval_holds_an_upload_by_its_checksum`, `an_assistant_reaches_the_same_tools_on_both_servers`, `an_assistants_cost_and_reason_are_recorded_alike_on_both_servers`, `an_html_route_refuses_with_its_status_on_both_servers`, `each_approval_step_names_who_may_decide_it`, `every_ended_run_is_charged_to_its_activity`, `several_approvals_in_one_request`). `corvid-runtime`'s library tests pass (1002).
- `cargo check --workspace --all-targets` is clean.

## Not tested

- A held run killed by a signal writes no line, so its spend is not charged. Nothing in a run sends one, and the run's own model calls were already paid for.
