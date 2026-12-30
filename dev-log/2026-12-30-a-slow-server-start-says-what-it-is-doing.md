# A slow server start says what it is doing

Readiness 1181, from the testers' third round. Two testers saw a built server that calls Python say nothing for up to 39 seconds on its first start after a build, on a busy machine. One saw an empty log at 5 seconds, before "preparing Python for this program's calls". The next starts took under two seconds.

## What was found

- The cause was not reproduced. On macOS here, a Python server's first start after a build said its first line at 0.35 s and listened at 0.53 s. With the route runner replaced by a fresh copy of the same file, so the system saw a new file, and with a data folder set, the first line came at 0.42 s.
- Before that first line, the server reads and hashes its route runner, which is 166 MB when `corvid` itself is a debug build, and starts that runner once to end the calls of servers that stopped. After it, the server starts a runner for each of its checks: Python, the runner that holds Python, the tables, webhooks, uploads and the contract's prices. Any of these can be slow on a loaded machine, or when a scanner reads a new binary as it is first run.
- The program's Python files are not imported at start, only at the first call, so a slow import is not the cause.

## What changed

A built server that has not listened 3 seconds into its start says which step it is on, and says so again every 10 seconds, until it listens or refuses: `corvid: still starting, 3 s in: checking its settings and tables`. A start that takes less than 3 seconds says nothing more than before. The steps are checking its handlers, settling what it keeps, ending the calls of servers that stopped, checking Python, starting the runner that holds Python, checking its settings and tables, and opening its port. The module is its own file (`start_progress_template.rs`). A line is never said after a refusal: each refusal ends the progress first, and the progress line is said while the step is held.

## Decisions

- **Name the step, not a guess at the cause.** The next slow start a tester sees names where the time went, which is what the item needs to be closed.
- **Three seconds, then every ten.** A quick start stays as quiet as it was; a slow one is never silent for long.

## Tested

On macOS: a new test, `a_slow_server_start_says_what_it_is_doing`, starts a built server whose Postgres database takes the connection and says nothing for five seconds. The log says "still starting, 3 s in: checking its settings and tables" at 3.1 s, while the check waits. Without the change, the log says nothing until the check gives up. The Python test that compares refusals at start in four ways passes, and so do the driver's library tests and the workspace check.

## Not tested

The testers' slow start itself, which was not reproduced. Linux and Windows here; CI runs them.
