# An approved run is held to its route's limit

Readiness 774. A request held for a person runs again, once approved, in a run that the approval's runner starts. A built server starts the approval's runner under the widest limit any route declares, because it does not know which route the approval resumes. When one route says `timeout: none`, the widest limit is none, and an approved run that did not stop itself at its limit was never ended: the person who approved it waited for an answer that never came.

## What changed

- The approval's runner reads the run's output as it is written and watches its time. A run that has not stopped a second after its own route's limit is stopped there, and the approval is answered with the route's late sentence, the one the run would have stopped itself with. The log says the run did not stop itself.
- That second is one constant, `request_limit::RUNNER_STOP_GRACE`. The built server, which gives a route's runner the same second, now renders it from there.

## Decisions

- **The process that started the run stops it.** The proposed fix had the runner tell the server which route it resumed, so the server could stop the approval's runner sooner. Stopping the approval's runner does not stop the run it started, which would go on alone. The approval's runner owns that run, knows its route from the held request, and needs no new line on the server's log.
- **The server still holds the approval's runner to the widest limit,** for the approval's own work around the run.
- **Only a declared number of seconds is watched,** as the run's own clock watches only that. An undeclared limit is the operator's setting, which the server keeps.

## Tested

On macOS: a new test in `a_request_past_its_time_limit_is_ended_on_both_servers` approves a held request whose run waits ten minutes, on `corvid serve` and on a built server, in a program with a `timeout: none` route. On the built server the run is frozen so it cannot stop itself. Before the change the approval was never answered. After it, the approval is answered within the route's limit and a second, with the same status and body as `corvid serve`, and the frozen run is gone. The other 12 tests in that file and the runtime's 1305 library tests pass, and the workspace compiles with all its targets.

## Not tested

Linux and Windows here; CI runs Linux. The new test is for Unix only, because it freezes a process with a signal. A run that freezes while it writes to the database is stopped the same way, but no test holds that case.
