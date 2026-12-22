# A built server keeps what its runner says

Readiness item 260, found with item 249.

**What was wrong.** A built server answers each request from a runner and reads what the runner writes to standard error. It reads its own lines out of that text: the run's id, the activity entry, a returned error's status, the answer's length and a live commit. It logged the rest only when the request failed. When the request succeeded, or was refused with a status, the rest was dropped. That included the runtime's own warnings, such as "could not export the run …: OTLP HTTP export failed" when a run cannot reach its collector, or "the activity store failed". `corvid serve` serves each request in its own process, so the runtime writes these warnings to its log as they happen.

There was one exception, and it is what made the gap hard to see. A runner that answered before it ended had what it wrote after the answer logged (`finish_after_answer`). So an export failure reached the log when the server saw the answer before the runner ended, and was dropped when the runner ended first. The new test sent six requests to a collector that refuses connections. Before the fix, `corvid serve` logged all six failures and the built server logged one.

**What.** One function in the generated server, `pass_on`, writes what a runner said to the server's log. It is called wherever a run ends without failing: a run that answered (exit 0 or a relayed answer), a run that answered before it ended, a route or sign-in refused with a status, and a stream that completed. The tail written after an early answer and the start check's words go through it too, so there is one copy of the rule. A run that failed is still logged by `log_failure` with its request, as before, and is not passed on twice.

**Why the whole text, not a filter.** The server already removes the lines it reads itself, so what is left is what the runtime wrote for the operator. `corvid serve` keeps all of it, so the built server keeps all of it.

**Order with item 249.** This change depends on #1114 (item 249) reaching `main` first. Before that fix, the run that decides an approval step wrote a false "approval … failed" line. Its decision succeeds, so the line was dropped. Passing on what a successful run says would have put that false line in the log. With item 249 fixed, the decision run says nothing there. `a_stop_at_the_next_step_is_not_logged_as_a_failure_on_either_server` now checks a log that really receives what the decision run says.

**Tested.**

- `what_a_request_says_reaches_the_servers_log::a_run_that_could_not_be_exported_is_logged_for_every_request_on_both_servers` runs the same program on `corvid serve` and as a built server. It sends six requests whose runs go to a collector that refuses connections, and holds that each server's log says six times that a run could not be exported. Before the fix the built server said it once.
- Also passing: the built-server tests that read a server's output, listed in the pull request.

**Not tested.** Warnings that need a failing store or provider to appear, such as "the activity store failed" or a provider token that could not be stored, go through the same function but no test produces them. The test uses the export failure because it can be caused on purpose on both servers.
