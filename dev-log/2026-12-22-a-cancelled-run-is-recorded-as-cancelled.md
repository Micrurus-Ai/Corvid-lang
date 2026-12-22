# A run the person cancelled is recorded as cancelled

Readiness item 297 (#1177), found by reading the code while fixing 289 (#1174, PR #1176).

**What was wrong.** Under `corvid serve`, cancelling a run (`POST /runs/<run>/cancel`) sets the run's gate. The run's code then stops at its next model or tool call with the interpreter's `ParallelArmCancelled`. `actions::run_with` recorded that outcome as an ordinary failure, so the person's record of the call said `failed` with "the request handler failed; the server log has the details". The server logged it as a failure, and the error's words are "parallel arm cancelled after a sibling failed". Only the run's own state, set afterwards in `action_runs::start` and the durable worker, said `cancelled`. A durable run cancelled while queued or waiting is ended in the queue and never runs again, and nothing touched its record, so it stayed `pending`.

**What.**

- `corvid_runtime::activity`: `PERSON_STOPPED` ("the person who started the run stopped it"), beside `CALLER_LEFT`, and `Execution::stopped_by_person(at_ms)`, a `cancelled` record with no `items_sent`.
- `action_runs::stopped_by_person(progress, outcome)`: the run was asked to stop and did not succeed first. This is the same rule the run's state already used.
- `actions::run_with`, where every run's outcome becomes its record, checks it before anything else, including a durable run that would otherwise wait on its provider. Such a run's record is `cancelled`, its answer is the cancelled run's 499 body, and its log line is `POST /actions/<name>: stopped, because the person who started the run cancelled it`. It returns `RunState::Cancelled` and is not counted as failed to run, so it is never retried.
- `durable_runs::cancel` writes the same record for a run cancelled in the queue.
- `action_runs::start` and the durable worker keep their own check of the run's state. With #1176, a streamed run ends with its stream, which `run_with` does not see, so the check stays where the stream's end is known.

**Decisions.**

- *Reason words.* "the person who started the run stopped it" matches the cancel route's "the person who started this run cancelled it" and reads well after the activity panel's "Stopped: ". "the person stopped the run" was considered and rejected: an assistant acting for the person can also start a run, and "who started the run" says exactly who.
- *The log.* The interpreter error keeps its words. It is the right sentence inside a group, where a sibling's failure cancels the arm. A real sibling failure never reaches the top of a run as this error: the group returns the sibling's own error, and only a cancelled enclosing arm or the run's gate makes a whole group come back cancelled. So serve now logs the person's stop in its own words and never reaches the failure log for it. There is no reachable top-level case to test for the sibling wording. `items_cancelled_by_a_failure_are_counted_and_the_run_fails` checks that a real failure stays `failed` and is not logged as a person's stop.

**Tests.**

- `serve_action_runs.rs::a_run_the_person_cancelled_is_recorded_as_cancelled` (new): an action with two model calls, cancelled while the first is held. The run ends `cancelled`, the second call never runs, the record is `cancelled` with the reason and no `items_sent`, and the log has the plain line and no failure line.
- `serve_action_runs.rs::the_starter_cancels_a_run_and_only_the_item_in_flight_finishes`: now also checks the fan-out's record and log.
- `serve_action_runs.rs::items_cancelled_by_a_failure_are_counted_and_the_run_fails`: now also checks the record says `failed` and the log has no stop line.
- `serve_durable_runs.rs::a_waiting_durable_run_is_cancelled_and_never_runs_again`: now also checks the record is `cancelled`.
- `corvid-runtime` `a_streamed_call_is_recorded_by_how_its_stream_ended`: the JSON form of `stopped_by_person`.
- Before the fix the two cancel tests read `failed` and the durable one `pending`. After it they pass. The run is listed in the pull request.

**Not tested.** The old log line was read from the code and not seen in a run: the failing tests stopped at the record. A durable run cancelled while busy is covered by the shared `run_with` path and has no test of its own. A built server gives no run receipts (`run_receipts_not_built`), so it has no runs or cancel to record.
