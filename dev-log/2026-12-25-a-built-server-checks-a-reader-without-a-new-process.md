# A built server checks a run's reader without a new process

Readiness item 332, the stronger form [run receipts on a built server](../docs/proposals/run-receipts-on-a-built-server.md) noted. A built server asked a fresh runner process who the caller was for every read of a run, and every second for each open progress stream.

## What changed

- **The server keeps one runner for every check.** It starts the program's runner with `CORVID_RUN_CHECK=serve` the first time a run is read, and asks it one line per check: the route, read or cancel, and the call's head (cookie, CSRF header, bearer). The runner answers one line: who the caller is, or the policy's refusal with its status and body. A runner that stopped is started again once, and a check it cannot answer is no such run, as before.
- **The check is the one a one-check runner makes, not a copy.** `run_check_exports::caller` holds it; the one-check path and the serving loop both call it. The session check gained a form that gives back its refusal (`authorize_or_refuse`) beside the one that answers it and ends the process, and reading a call split into its head and its body (`call_without_body`), so the loop reads heads the way a run does.
- **Revocation still takes effect at once.** Each check reads the session store afresh, as the runner started per check did.

## Measured

An Apple M3, 2026-12-25. One built server (`corvid build --target=server` from this checkout's dev build, runtime library from the dev build), one finished run, five rounds of 40 reads each; each figure is a round's median.

| Read | Runner per check | Kept runner |
| --- | --- | --- |
| A run, checked | 10.1 to 10.3 ms | 1.34 to 1.49 ms |
| No such run, no check | 0.11 to 0.15 ms | 0.12 to 0.15 ms |

The before column was measured with the same harness on the same machine, with this change stashed. Item 332 had asked for a release runtime library; this was not measured with one, and the remaining 1.3 ms is mostly opening the session store for each check, which keeps revocation exact.

## Tested

- `a_run_receipt_is_given_alike_on_both_servers` (a starter's read, another person's, a read with no sign-in refused 401 with its body), `a_runs_progress_is_followed_alike_on_both_servers` (the per-second re-check), `a_run_is_cancelled_alike_on_both_servers` (the cancel check), all comparing both servers.
- The receipt test caught one mistake on the way: the refusal's body was sent as JSON, which the server read as no text; it is sent as the text a one-check runner prints.
- `corvid-runtime --lib` (1079), `corvid-driver --lib` (315), `cargo check --workspace --all-targets` and the launch check, on `main` after #1379.

## Not tested

- A kept runner that dies between checks being started again: nothing in the tests kills it.
- Many checks at once: they take turns on one runner, and no test measures the wait under load.
