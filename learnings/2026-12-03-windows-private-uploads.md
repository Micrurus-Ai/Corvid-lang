# 2026-12-03: `disk_over_mb` works on Windows

A route that holds large uploads on disk, `@upload(..., disk_over_mb: N)`, now serves on Windows as well as Linux and macOS. The server keeps the files in a directory that only its own Windows user can read. If that directory belongs to another user, the server refuses to start instead of writing people's files there.
