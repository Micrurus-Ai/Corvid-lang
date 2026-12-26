### A stream left early records its end before the run completes

Readiness 617. `a_stream_left_early_is_in_the_trace_when_the_run_returns` failed on CI (run 51957588801, "workspace tests (rest)") with "attempt 1: the call's result comes before the run's completion". The test runs only the interpreter.

**The cause.** A streamed prompt left early records its call when its producer task stops. Dropping the stream only aborts that task, so since #381 a run waits for the producers it left before it writes `RunCompleted`. That wait was one list for the whole process. Another run that reached its wait first took this run's producer off the list and waited for it there. This run then found nothing to wait for and completed before its call was recorded. The earlier fix held for one run at a time; it failed whenever another run was finishing at the same moment. In the test binary that is any other interpreter test leaving a stream, such as `a_stream_left_early_is_recorded_at_a_bound_on_both_tiers`, which runs the same program. Under `corvid serve` it is any two requests.

A producer still waiting to hand over a piece when its stream is dropped is not stopped by the time its run moves on: the abort only schedules it, and the run's own thread goes on to write `RunCompleted` without yielding. So once another run takes that producer, the failure is close to certain, not a rare timing. The CI test's answer fits the stream's buffer of sixteen pieces, so its producer had usually finished before the loop left, which is why it failed only now and then.

**The fix.** Each run has its own list (`corvid-vm/src/value/run_producers.rs`, `RunProducers`). A run sets its list around its body, as a tokio task-local. A stream's producer, spawned under it, belongs to that run, and is spawned inside the same scope, so a stream made inside another stream's producer (a streaming agent's body, a merge) belongs to the run too. A dropped stream hands its producer to its own run's list, and the run waits for exactly that list, looping until it is empty, since a producer that stops drops the streams it read. A stream spawned outside any run is stopped and nothing waits for it, which is all the old list did for one, unless another run happened to.

**Decisions.**

- *A task-local, not a field passed to each interpreter.* Streams are made in about ten places, several in free functions or inside producer tasks with no interpreter, and sub-interpreters are made in about ten more. A field would have to reach every one, and a missed one would bring the race back silently. Every stream producer is spawned through `StreamValue::spawn_producer`, so carrying the run there covers them all. The only other spawn in `corvid-vm`, an ensemble's member calls, makes no stream.
- *Wait, do not record synchronously.* Unchanged from #381: the recording stays in one place, the stream's own end.
- *No sleep, no yield.* The order is held by waiting for the task itself.

**Reproduced.** `runs_leaving_streams_at_once_each_wait_for_their_own` runs four interpreter runs at once on four threads. Each answer is twenty-eight pieces, longer than the buffer, so each producer is still waiting when its loop leaves; each run then does a little more work, so one run finishes while another's producer is stopping. It repeats this 100 times and reads each trace at once, with no sleep anywhere.

- Before the fix it failed 10 runs of 10, each on round 0, with "the abandoned call's usage is recorded before the run returns" (left 0, right 1).
- A first version, with the CI test's short answer, passed 10 of 10 before the fix: the producers had finished before their loops left, so nothing was waited for.
- The CI test failed before the fix when run beside the stress test ("attempt 290: the abandoned call's usage is recorded before the run returns"). That is the cause shown directly: another run took its producer.

**Native code.** A built program has no producer task. Its stream is pulled on the program's own thread, and when the loop lets it go the provider's stream is dropped there, which records the call, before the agent returns. So native code has no such race. `a_stream_left_early_is_recorded_at_a_bound_on_both_tiers` now also checks, on both tiers, that the call's result comes before the run's completion.

**Found and filed.** Two cases still record after `RunCompleted` on the interpreter: a stream kept in a local and left early, which the run's environment holds past its end, and a stream the entry agent returns that its reader drops early, whose end hook writes `RunCompleted` before the producer stops. #381 named both as not covered; they are now on the backend roadmap.

**Tested** (WSL, debug build):

- With the fix, the stress test and the CI test together, run as one binary 60 times (10, then 50): 60 passed.
- `corvid-driver --test native_prompt_streams`: 25 passed. This includes the both-tier check that the call's result comes before the run's completion in the interpreter's trace and in the built binary's.
- `corvid-vm --lib`: 349 passed, 1 ignored.
- `corvid-runtime --test record_interp --test replay_primitive_interp`: 1 passed, 1 ignored, and 9 passed.
- `corvid-driver --test replay_orchestrator`: 11 passed.

**Not tested.**

- The whole workspace suite; CI runs it, with `full-ci`.
- macOS and Windows.
- The stress test with the old code and one run at a time, which would show that the four runs together are needed to fail. The CI test failing beside it is the direct evidence instead.
