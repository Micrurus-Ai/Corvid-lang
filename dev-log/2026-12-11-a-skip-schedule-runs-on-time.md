### A schedule declared `missed: skip` runs on time

**Why.** A wrong result, found by the breadth test's sixth application (market readiness, item 110; breadth test finding 25). `schedule "* * * * *" ... missed: skip` never ran: across two minute boundaries the schedule's last-fire time advanced, no job was queued and nothing was printed. With `missed: run once` the same schedule ran on the minute. The jobs guide's own example is declared `missed: skip`.

**Cause.** `corvid schedule run` called the recovery routine on every tick. That routine treats every fire that came due since the schedule was last checked as missed and applies the schedule's policy, which is right when a scheduler starts after an outage. On a running scheduler it made the on-time fire a missed one, a few milliseconds late, and `skip` skipped it. `run once` and `run each` enqueue what they find, so they hid the fault.

**What changed.**
- `tick_schedules_at(now, running_since, ...)`: a fire that came due after the scheduler's previous tick is on time and is enqueued whatever the policy; only earlier ones are missed and go to the policy. The first tick has no previous one, so everything it finds was missed, as before.
- `recover_schedules_at`, which `corvid jobs schedule recover` uses, is that with no previous tick: unchanged in what it does.
- `corvid schedule run` remembers when its last tick looked, and prints a line when a tick skips fires.
- The jobs guide says what a missed run is.

**Decision: what "on time" means.** A fire is on time when a scheduler was running as it came due, measured from that scheduler's previous tick. A grace period in seconds was the alternative; it would call a fire on time when no scheduler ran, or missed when one did, depending on a number someone chose. A tick held up past several fires, with the scheduler running throughout, missed none of them, and each runs.

**Tested.** Four unit tests: a `skip` schedule runs a fire that comes due while the scheduler runs, once; it skips the five that came due while none ran and then runs the next on time; a late tick runs every fire since the one before; `run once` runs one for the missed and then each on time. The queue's 45 tests and the durability tests pass. The experiment that showed the fault, repeated with the fix: the `skip` schedule queued a job on the minute, it ran, and its rollup was stored.

**Not tested.** The first unit test could not be run before the fix, since it calls the new function; the before is the experiment. Two schedulers running against one queue at once. The line the scheduler prints when it skips has no test.

**Still to do.** Tick item 110 on the list once the breadth test's pull request, which files it, has merged.
