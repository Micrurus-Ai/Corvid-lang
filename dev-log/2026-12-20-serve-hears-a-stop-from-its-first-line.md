# corvid serve hears a stop from the moment it says it is listening

Found by reading, after the same race was fixed in a built server (19dc6d23e).

## What was wrong

`corvid serve` printed "corvid serve: listening on ..." and registered its stop signals afterwards, the first time it waited on them. Whatever reads that line may stop the server at once: a test, a service manager, a script. A termination signal that arrived in the gap took the default action and ended the process, with no drain: a request in flight was cut and runs answered before the stop were not sent to the collector.

## What changed

`StopSignals::listen()` registers the signals and is called before the listening line is printed; the server waits on what it returns. Unix registers interrupt and terminate; Windows registers Ctrl-C and Ctrl-Break. The behaviour after a stop is unchanged.

## Tested

- `serve_smoke::a_stop_sent_as_soon_as_serve_listens_is_heard`: eight starts, a termination signal sent on reading the listening line each time, a clean exit expected each time. Passed.
- `sigterm_drains_an_inflight_route_before_exiting`, `serve_recorded_answers` (4), `a_built_server_can_be_told_to_keep_nothing` (3), and `cargo check --workspace --all-targets`: passed.
- These were built and run on the macOS session's machine, not on the one the change was written on.

## Not tested

- **The new test did not fail before the fix.** Run against the old code, 80 stops in 10 runs lost the race 0 times on that machine. The fix removes the gap by construction; the test holds the behaviour and would catch the handler being moved back only when the race is lost.
- The Windows arms were not compiled locally; the pull request's Windows job is their proof.
- The rest of `serve_smoke` was run there: 33 passed, and 2 that load Python tools failed with or without this change, from that machine's Python setup.
