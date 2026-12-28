# A built server holds its own start

Readiness item 720. Proposal: `docs/proposals/a-built-server-holds-its-own-start.md`.

## What changed

- `live_process.rs` is handed its random bytes (`LiveProcess::open_with`, `alone_with`, the `Draw` type), and writes its own hex. It now reads nothing of the runtime but `process_lock`. The runtime's `open` and `alone` pass `corvid_crypto` (`live_process_draw.rs`), so every existing caller is unchanged.
- The runtime exports both files' text (`PROCESS_LOCK_SOURCE`, `LIVE_PROCESS_SOURCE`). The built server writes them in beside its start module, as it does `answer_headers.rs`, so both servers take a start's lock by one piece of code.
- The built server's parent takes its start's lock in `<data dir>/server-starts/`, drawing its name with `getrandom::fill`. `getrandom` is a new dependency of a built server. It then starts one runner with `CORVID_SERVER_START_END_ENDED=1` to end the calls of ended starts. At a stop on purpose it starts one with `CORVID_SERVER_START_END_OWN=1` to end its own calls, then lets go of the lock.
- `CORVID_SERVER_START_HOLD` and the stop line are gone. A server built by an earlier release is one binary with its own runner, so nothing crosses versions. The data directory's layout is unchanged.
- `unanswered_calls::end_calls_of_start(store, id, at)` ends a start's calls by its ID. `end_calls_of` calls it, so `corvid serve` is unchanged.

## Found and strengthened

The old runner's failures were said twice over, as "corvid: corvid: …": it passed a message that already began with "corvid: " to `stop`, which adds it again. The new runner passes the plain words, and the parent strips the runner's prefix before it says the error itself.

## Tested

- New `a_killed_built_server_s_calls_end_at_the_next_start`. A built server is killed with SIGKILL while a call waits on its model. The moment the server is reaped, its start's lock must be free, and a server started at once must record the call as stopped on its first start. It passes. On the old code, with a 300 ms pause added locally before the runner let go, it failed at the lock assertion. The pause was removed again.
- `a_stopped_server_finishes_its_requests` (2): a stop at the deadline still records the cut-off call alike on both servers. `two_servers_run_an_approved_request_once` (3) also passes.
- corvid-runtime lib (1226), including the new `a_name_is_its_draw_in_lowercase_hex`, which holds the embedded hex to `corvid_hex`. corvid-driver lib (375), including the render test that the module carries the runtime's own text.

Not tested: Windows, where a built server is not run by these tests; the whole workspace's suite.
