# A built program's replay divergence ends cleanly

Readiness 380.

## What changed

A built program that replays a recording and finds that the run went another way used to panic inside an `extern "C"` function. A panic cannot unwind out of such a function, so after Corvid's own message the program aborted with "fatal runtime error: failed to initiate panic, error 5, aborting". This happened for every replay failure in native code: a divergence found at a call, one found when the run ends, a trace that does not load, and a mutation that does not fit.

Now every native replay failure ends through `outage::stop_program`, the path every other native failure takes. The program prints Corvid's message on standard error and exits with status 1.

- `ffi_bridge::panic_if_replay_runtime_error` is now `stop_if_replay_failed`, with the same callers.
- `corvid_trace_run_started` and `corvid_trace_run_completed_json` no longer panic when the runtime refuses the run's start or end; they stop the program by the same path, so the divergence found when the run ends reads like the others.
- `outage::stop_program` is visible across the crate.

## Decisions

- **Stop, do not hold.** A replay that diverged cannot go on to a correct answer, so it is never held for a library's host or a `try` to catch. It stops the program, as it always meant to.

## Tested

- `native_replay_divergence_found_at_the_runs_end_stops_cleanly` (new): a recording with one extra call before its end makes the replay diverge at `run_completed`. The program exits 1, its error stream names the divergence, and it carries no "panicked at", "fatal runtime error" or "RUST_BACKTRACE". It failed before the fix with the abort.
- `native_replay_divergence_reports_mutated_step` now checks the same exit and error stream for a divergence found at a call. It failed before the fix too.
- The rest of `replay_native`, `replay_differential`, `replay_mutation`, `corvid-runtime`'s library (1126), the driver's replay tests and `corvid-cli`'s `replay_finds_its_program`.

## Not tested

- A built server's route runner replaying a recording. It ends through the same function, which answers a served stream first, but no test drives a divergence there.
- Windows and Linux; CI runs them.

## Stability

A diverging replay of a built program used to end by an abort, with a signal and no exit status. It now exits with status 1. A script that tested only for failure sees no difference.
