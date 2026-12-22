# A runner's early end runs its shutdown on Windows

Readiness item 77. This follows [a probe says why its trace stayed](2026-12-22-a-probe-says-why-its-trace-stayed.md).

**What was wrong.** The second nightly run of the command line's tests on Windows (run 51022563889) still found five traces where one belonged to the request. It printed no reason, though the shutdown now prints one when a removal fails. So the removal never ran.

- Native code ended early with `std::process::exit`. On Linux and macOS that calls the C library's `exit`, which runs what the program registered with `atexit`. On Windows it ends the process at once, and nothing registered runs.
- The runtime's shutdown is registered with `atexit`. On Windows, a run that ended early therefore never ran it. Anything a run that ends early leaves to shutdown was skipped: a check's trace was not removed, and a held upload was not removed.
- A built server also threw away what a probe's runner wrote to its error output when the probe passed, and what the runner said while printing its start lines. A runner's reason for keeping a trace could never reach the log.

**What.**

- `ffi_bridge::process_end::end_process` ends the process through the C library's `exit` on every platform, after flushing Rust's buffered output. Every early end in native code (55 places) goes through it.
- `process_end::tests::native_code_ends_early_only_through_end_process` fails if native code uses `std::process::exit` again. It failed before the change and passes after.
- The built server passes on what `/readyz`'s runner says when it passes, and what the start lines' runner says.

**Tested.**

- The new test, then the runtime library's tests (920).
- `native_routes` (30) on macOS, where nothing changes, since `std::process::exit` already ran `atexit` there.

**Not tested.** Windows itself: this Mac cannot run it. The next nightly run of `windows-command-line.yml` is the proof, through `a_built_servers_start_up_checks_and_readiness_probes_are_not_runs`. If the traces still stay, the server now passes on the runner's reason.

**Found by the first Windows run of this change (run 51059768456).**
- The probes' test passed: the traces are removed.
- Two tests that stop a run on a declared `@budget` failed. With the shutdown now running on Windows, a run stopped from inside the async runtime (a budget reached while a prompt or a stream runs) panicked in it: "Cannot drop a runtime in a context where blocking is not allowed". The budget's answer was lost, and the server answered `handler_failed`.
- The shutdown now drops the bridge, which owns the runtime, on a thread of its own when it is called from inside the runtime.
- On macOS the two tests passed before and after. Whether the change holds on Windows waits for the next Windows run.
