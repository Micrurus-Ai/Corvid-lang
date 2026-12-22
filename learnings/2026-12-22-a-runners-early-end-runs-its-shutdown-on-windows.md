# A built program ends the same way on Windows

When a built program or a built server's runner stops early (a refusal, an answer it has finished, a check at start, a readiness probe), it now runs the runtime's shutdown on Windows, as it already did on Linux and macOS. On Windows, a check's trace is no longer left in the traces directory, and a run's last trace and its export are finished, before the process ends.

If a built server's readiness probe passes but its runner had something to say, such as a trace it could not remove, the server's log now shows it.
