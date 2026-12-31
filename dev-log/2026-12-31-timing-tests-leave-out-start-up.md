# Timing tests measure the waiting, not how fast a process starts

Readiness 794. pc reported three parity tests failing on a Windows machine, on `main` too: `fan_out::compiled_runs_wait_at_once_up_to_the_limit`, `outages::a_call_past_the_timeout_takes_the_fallback_and_one_in_time_answers` and `parallel::compiled_arms_wait_at_once`, at about 2.3 s, 1.9 s and 2.4 s.

## Cause

Each test timed the built program from start to end against a fixed bound, with a margin for the process to start. Two 600 ms calls at once measured 2.4 s there, more than the 1.2 s they take one after another. So the time was in starting and ending the process (a new binary, with the leak detector on), not in the waiting the tests hold. The bounds were set on a Mac, where a process starts in well under the margin.

pc then measured the cause more closely on that machine: the first launch of a newly written program took 2.42 to 2.68 s, and every later launch 15 to 31 ms (five programs, four launches each). A first version of this change timed the idle program at its fastest of three launches, a later launch, while each test timed its program's first launch, so the tests still failed there.

## What changed

`run_timed` (in `tests/parity.rs`) launches a built program once without timing it, then times a second launch. `time_to_start_and_end_a_built_program` builds a program that calls the same test tool once, answering at once, and takes the least of three such timed launches. Each of the three tests now bounds its time by that plus the waiting it allows:
- two 600 ms arms at once: under 1.0 s more (in sequence, 1.2 s more);
- three 500 ms runs under `at most 3`: under 1.1 s more (in sequence, 1.5 s more);
- four 400 ms calls cut off at 30 ms: under 1.2 s more (in sequence, 1.6 s more).

A program that waited one call after another still fails each test, on any machine. The lower bound of `at most 1` (at least 1.5 s) needs no change.

## Tested

On macOS: the three tests pass, and so does `no_parity_file_builds_around_the_gate`.

## Not tested

- Windows, where the failures were seen. pc ran the first version there and found it still failed, for the first-launch cost above. This version has not run there yet.
- No CI job runs the parity suite on Windows. Adding one is a workflow change, left for its own pull request with the runner cost weighed.
