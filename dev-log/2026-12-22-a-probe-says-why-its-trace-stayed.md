# A probe says why its trace stayed

Readiness item 77.

**What was weak.** On Windows, a built server's start-up checks and readiness probes still left a trace file each, after #1147 closed the tracer before the removal. The first nightly run of the command line's tests on Windows (run 50987606152) found five traces where one belonged to the request. `trace_directory::remove_run` threw the system's error away, so nothing said why the file stayed.

**What.**

- `remove_run` returns the error instead of `false`.
- On Windows it tries again for up to half a second, 25 ms apart, while the file is there. A file that was just closed can still be held for a moment by another program that opened it, such as a scanner, and Windows refuses the delete until it lets go. This is the likely cause, not a proven one.
- The runtime's shutdown prints the reason when a check's trace still stays, so the next nightly says what held the file.
- The hourly sweep keeps counting only what it removed.

**Tested.**

- `trace_directory::tests::a_trace_that_cannot_be_removed_says_why`: a missing trace gives `NotFound`, and a closed one is removed with its large values.
- `native_routes::a_built_servers_start_up_checks_and_readiness_probes_are_not_runs` on macOS.

**Not tested.** The Windows behaviour itself: this Mac cannot run it, and the unit test above passes without the retry. The next nightly run of `windows-command-line.yml` is the proof. If it fails again, its log now names the reason.
