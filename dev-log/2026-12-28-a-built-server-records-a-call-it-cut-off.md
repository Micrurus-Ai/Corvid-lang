# A built server records a call it cut off

2026-12-28. Readiness 424, the built server's half. `corvid serve`'s half was #1481. Runs on both servers, held by tests that run both.

## What was wrong

A built server stopped while a call was running ended the call with no answer at the drain deadline, and the person's record of it said `pending`, also once the server started again. A built server that was killed left the same. `corvid serve` records both as `failed`, "the server stopped before this call answered" (`corvid_runtime::unanswered_calls`).

## What changed

- **One runner holds the server's start.** The rule needs a lock the operating system lets go of when the server ends, held by the server's start, and the activity store, which a built server's parent cannot reach: it carries no runtime. So the parent starts one runner with `CORVID_SERVER_START_HOLD=1`, before any thread, as it starts the runner that holds Python. The runner (`ffi_bridge/server_start_exports.rs`) begins the `ServerStart`, ends the calls of starts that have ended (`end_calls_of_ended_starts`), and prints the start's ID. The parent sets `CORVID_SERVER_START` to it, so every route runner inherits it, and holds the runner's input open while it runs.
- **Every route runner writes for that start.** The runner's one place that opens the activity store, `activity_store()`, passes it through `unanswered_calls::for_runner`.
- **A stop ends this start's calls.** At an ordinary stop, and at the drain deadline before the server exits, the parent writes `stop` to the holding runner, which ends the calls this start holds (`end_calls_of`) and lets go, and waits for it. A parent that is killed closes the runner's input without that line: the runner lets go, and the next start ends what was left, as for a killed `corvid serve`.
- The names the two sides share (`HOLD_START_ENV`, `SERVER_START_ENV`, `STOP_LINE`) are the runtime's constants, filled into the generated module from there (`server_start_render.rs`), so the two cannot drift.
- A server with no data directory keeps no record between requests, and starts no holding runner. One told to keep nothing has a directory for its run, and does.

## Decisions

- **A runner holds the lock, not the parent.** The parent could take the lock with the standard library alone, since the runtime's lock is the standard library's file lock. But the rule around it, a fresh random name and a retry when another start removes the file between its making and its locking, is in `live_process`. Copying it into the template would be a second copy. The runner calls the one copy. The cost is filed as 720: a killed parent's runner notices its input close a moment later, not at once.
- **A killed parent does not end its own calls.** The runner could end them when its input closes, but route runners may still be finishing them, so it does what `corvid serve` does when it is killed: it leaves them for the next start.
- **The lines it prints** use the built server's prefix, `corvid server:`, with the runtime's words (`said_at_start`, `said_at_stop`).

## Tested

On macOS, one run each:

- `cargo test -p corvid-cli --test a_stopped_server_finishes_its_requests`: 2 passed. `a_request_past_the_deadline_is_ended_alike_on_both_servers` now asserts `from_built == from_serve`: the same answer, words, exit status, record at the stop and record after a restart. Before this change the built server's record was held at `pending` there, so the old code fails the new assertion.
- `cargo test -p corvid-cli --test a_request_that_never_answered_is_recorded_as_stopped`: 3 passed. `a_call_cut_off_by_a_killed_server_reads_as_stopped_once_a_server_starts` runs on `corvid serve` and on a built server, each killed mid-call with `SIGKILL`, and both read the call and an earlier release's pending call as stopped after a restart.
- `cargo test -p corvid-driver server_start_render`: the generated module's names come from the runtime.
- The 75 built-server test files that touch records, approvals, receipts, traces or stops, run together with `--no-fail-fast`: 196 passed and 1 failed on the first full run, `a_refused_caller_leaves_the_same_trace_on_both_servers` (below). After the fix it passes, and so do `a_built_server_keeps_python_warm` 3, `a_run_receipt_is_given_alike_on_both_servers` 1 and `a_runs_progress_is_followed_alike_on_both_servers` 1. `a_built_program_carries_its_own_python` reported 2 passed in no time, so it likely skipped its Python part on this machine.

## Not tested

- Windows. The lock is the standard library's on both, and the runner's input closes when the parent ends on both, but no Windows machine ran it here. CI runs it.
- A built server and `corvid serve` sharing one data directory at once. Each holds its own start in `server-starts/` by the same rule, so each should leave the other's calls alone, but no test runs the two together.
- A run started with `Prefer: respond-async` cut off by a built server's stop. Its record is written by a route runner through the same store, so it should end the same way; no test holds it on a built server.
- `scripts/both_engines.py` and the full workspace.

## Found on the way

- **A built server ran its handlers before it checked them.** The first wide run failed `a_built_server_without_its_handlers_names_where_it_looked`: with the handlers moved, the new runner failed to start before the server could say where it looked. The check that the handlers are there, and are the ones the server was built with, ran inside the server after the private directory's runner and the Python host had already been started from that file, so a replaced file was run before it was refused. It now runs first in `main`. Its own commit.
- **A runner that lives as long as its server left a trace meanwhile.** `a_refused_caller_leaves_the_same_trace_on_both_servers` found the new runner's trace in the traces directory: a runner that is not a run removed its trace only at its end, which for a runner living as long as the server comes a moment after the server has gone, or never if it is killed. The runner holding the start, the Python host and the run checker now remove it as they start (`state::not_a_run_from_now`). Its own commit.

- 720: the lock is held by a runner, so a killed parent lets go a moment late (above).
- 426, still open: a caller that leaves a plain action on a built server lets the call run on. That is the next piece.
