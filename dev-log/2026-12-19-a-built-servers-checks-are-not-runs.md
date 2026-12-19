# A built server's checks and probes are not runs

A built server asks its route runner questions that run no program code: whether sign-in is configured (`CORVID_SIGN_IN_CHECK`) and whether its tables match (`CORVID_TABLES_CHECK`) before it listens, what to say at start (`CORVID_KEPT_STATE_LINE`), and, on every `/readyz`, whether its stores answer (`CORVID_READY_CHECK`). Each answer ends the process, and the runtime's shutdown sent each one to the program's declared collector as a run.

## What was wrong

- A collector received an empty run for every readiness probe: an orchestrator probing every few seconds filled it with runs nobody made.
- The server waited for each export. Against a collector taking three seconds, the start-up line took six, and a request sent just after the server said it was listening waited for it. Found when the built server began asking for its start lines with no data directory, and `a_built_server_answers_before_its_run_reaches_a_slow_collector` failed (6.2s against its 2s bound).

## The fix

Each of the four modes marks its process as not a run (`ffi_bridge::state::not_a_run`) before it answers, and `corvid_runtime_shutdown` sends nothing to the collector for such a process. Program code never runs in these modes, so nothing a person did goes unexported.

## Test

`native_routes.rs`: `a_built_servers_start_up_checks_and_readiness_probes_send_no_run_to_its_collector` starts a built server with a collector, probes `/readyz`, sends one request, and holds that everything the collector hears names that request. It failed with the export left on and passes with the mark.

## Not done

Each such process still writes a trace file into the trace directory, as before. Whether a check that is not a run should leave a file there is a lineage question; it is passed to whoever owns lineage, not decided here.
