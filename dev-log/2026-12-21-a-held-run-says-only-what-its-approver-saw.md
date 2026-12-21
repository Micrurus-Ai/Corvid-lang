# A held run says only what its approver saw

Readiness item 249, found with item 71.

**What was wrong.** A built server decides each step of a request with several approvals by running the held request again in a run of its own. That run stops at the request's next `approve`, and says what its approver saw on its grant line, which the runner decides by. It also wrote `corvid_approve_sync: approval `SendMoney` failed: approval queued for review`, though nothing failed. `corvid serve` writes nothing there.

**What the item got wrong.** The item said the line reached the server's log. It does not. The runner passes the held run's other lines on to its own standard error. But the server keeps a runner's standard error only for a request that fails, so after a successful decision the line is dropped. It would have appeared in the log of a decision that failed for another cause, as a second, false failure. The new test reads both servers' logs as a request steps through its approvals, and holds that neither logs a failed approval. That test passes with and without the fix. The test that fails without the fix is the one that reads the held run's own output.

**What.** `corvid_approve_sync` stays quiet when the approval was refused because the held run's approver reached the next step, or a step no reviewer granted. The grant line already says both, and the runner decides by it. Any other refusal is logged as before.

**Tested.**

- `several_approvals_in_one_request::a_held_run_that_stops_at_the_next_step_says_only_that` builds the server and holds a request. It reads the held request from the server's own store (`HeldRequestStore`) and starts the handlers as a held run, as the runner does. It then reads what the run says: the last grant line names `SendMoney(7)` as the next step, and nothing else is said. Without the fix it fails on the line above.
- `a_stop_at_the_next_step_is_not_logged_as_a_failure_on_either_server` reads the log of `corvid serve` and of the built server as a request steps through its two approvals.
- Also passing: the rest of `several_approvals_in_one_request`, corvid-runtime `--lib granted`, and `cargo check --workspace --all-targets`.

**Not tested.** A held run refused for another cause, such as an approver that could not be reached, still logs its line. No test reaches that case.

**Found.** For a request that succeeds, a built server drops everything its runner wrote to standard error. A warning a handler logs during a successful request never reaches the server's log. Whether `corvid serve` logs such a warning was not checked. Filed as readiness item 260.
