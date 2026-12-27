# What Python prints reaches a built server's output

Readiness 432.

## What was wrong

A built server starts one Python host and reads its first line of output: its address and token. The template read that line through a buffered reader it then dropped, which closed the host's standard output. It also read the host's error stream and threw it away.

A Python function that called `print()` then wrote to a closed pipe. The call failed, and the request was answered `500` ("the request handler failed"). Under `corvid serve`, where Python runs inside the server, the same function answered `200` and its line appeared on the server's output. It was filed as lost output while settling [Python calls run side by side](../docs/proposals/python-calls-run-side-by-side-when-declared.md). The test showed it was a failed request, not only lost output.

## What changed

- The template keeps the host's standard output open after the first line and copies what follows to the server's own standard output.
- The host's error stream is copied to the server's error stream.
- Both are copied as they come, so a full pipe never stops the host.
- The first line, which holds the token, is still read by the server alone and never printed.

## Tested

- New `what_python_prints_reaches_the_servers_output_on_both_servers`. A route calls a Python function that prints one line and writes one to `sys.stderr`. On both servers the request answers `200` with the value, the first line reaches the server's standard output, and the second its error stream. Before the fix the built server answered `500` and neither line arrived.
- `a_built_server_keeps_python_warm` (3, including the check that the host's token never reaches the server's output), `a_python_call_runs_alike_on_both_engines` (4), `a_python_program_is_checked_before_it_starts` (4), `a_python_exception_is_an_err` (3), and the driver's Python unit tests (23).

## Not tested

- Windows, which this machine is not. The copy uses only the standard library.
