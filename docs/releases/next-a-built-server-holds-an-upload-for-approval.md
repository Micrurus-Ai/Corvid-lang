# A built server holds an upload for approval

This page is the record the next release's notes copy under "what is new". It is not a release's notes by itself.

## What is new

A route that takes a file and is behind `@approval` now builds with `corvid build --target server`. Before, the build refused it.

- When a request waits for approval, the server keeps the file in `kept_uploads/` in its data directory. The folder is private to the server's user, and each file has a random name.
- The held request names the file by its SHA-256. It never holds the file's bytes.
- The reviewer sees the file's name, media type, size and SHA-256, never its contents.
- When the reviewer approves, the handler runs on the same bytes. If the file is missing or changed, the run is refused with "the file this request was held with is gone or changed", the approval stays pending, and the reviewer can read why.
- The file is deleted once the approval is decided or denied.
- A file larger than the route's `disk_over_mb` stays on disk for the approved run. It is read only when the handler calls `bytes()` or `text()`.
- At start, the server removes kept files that no held request names and that are more than an hour old.

## What did not change

`corvid serve` holds such a route the same way, through the same code (see "`corvid serve` holds an upload for approval"). Every other route builds and runs exactly as before.
