# A readiness probe leaves no trace on Windows either

A built server's check at start and each `/readyz` probe are not runs, so the trace each one opens is removed when it ends. On Windows the trace was left behind: the file was still open when it was removed, and Windows does not delete a file that a handle still holds. The tracer now closes its file first, for every copy of it, and a copy that writes afterwards writes nothing. A Windows server's traces folder now holds the runs it served and nothing else, as on Linux and macOS.
