# Built servers hold a large upload on disk

A route that declares `@upload(max_mb: 80, ..., disk_over_mb: 16)` now builds as a server. A file past the threshold is held on disk as `corvid serve` holds it: in a private directory under the data directory's `uploads`, read only when the handler calls `bytes()` or `text()`, and removed when the request ends. A trace records the file's SHA-256, never its content. A server whose directory cannot be made private refuses to start, naming why.

An upload route on a built server is now bounded by its own `@upload` limit, not the 2 MB request cap, so a file under `max_mb` is taken as `corvid serve` takes it.

An upload route behind `@approval` is still refused at build, naming it.
