# A probe leaves no trace on Windows

**What was wrong.** A one-off Windows run of the command line's tests (item 77, a probe branch never merged) failed `native_routes::a_built_servers_start_up_checks_and_readiness_probes_are_not_runs`: five trace files where one was expected. A process marked as not a run removes its trace in `corvid_runtime_shutdown` through `trace_directory::remove_run`, after dropping the bridge. But other handles to the runtime, and so to the tracer's shared file, can outlive the bridge; on Unix removing an open file works, on Windows it fails and the error is ignored.

**The fix.** `JsonlTraceWriter::close` takes the file out of the shared slot and flushes it, so every clone of the tracer lets go at once and later appends write nothing. `Tracer::close` exposes it, and `corvid_runtime_shutdown` calls it before removing a not-a-run trace. Closing is only done on that path, so a real run's trace is untouched.

**Alternatives.** Dropping every handle before removing was not reachable: the handles live in places the shutdown does not own. Retrying the removal would have hidden the cause and still failed while any handle stayed open. Opening the file with delete sharing would have needed Windows-specific open flags in the writer, and a deleted-but-open file on Windows keeps its name until the last handle goes, so the directory would still show it.

**Tested.** `tracing::tests::a_closed_trace_can_be_removed_and_is_not_written_again` (close with a clone alive, remove the file, a later emit through the clone does not bring it back): passes on macOS. On macOS it would pass without the fix too, since Unix removes open files, so CI's Windows job now runs it, where it is the test that fails before and passes after. The native routes start-up checks test passes on macOS after rebuilding the native runtime.

**Not tested.** The Windows run of the test and of `native_routes` happens on the pull request's and `main`'s Windows job, not on this machine. `native_routes` itself still does not run on Windows in CI; that is item 77.
