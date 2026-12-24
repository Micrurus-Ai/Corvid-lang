# `corvid serve` holds an upload for approval

This page is the record the next release's notes copy under "what is new". It is not a release's notes by itself.

## What is new

A program with a route or action that takes a file and is behind `@approval` now starts under `corvid serve` with a data directory (`CORVID_SERVE_DATA_DIR`). Before, `corvid serve` refused to start with it.

- While the approval waits, `corvid serve` keeps the file in `kept_uploads/` in its data directory, as a built server does. The folder is private to the server's user, and each file has a random name.
- The held request names the file by its SHA-256. It never holds the file's bytes.
- The reviewer sees the file's name, media type, size and SHA-256, the same text a built server shows, never its contents or where it is kept.
- When the reviewer approves, the handler runs on the same bytes. If the file is missing or changed, the run is refused with "the file this request was held with is gone or changed", the approval stays pending, and the reviewer can read why.
- The file is deleted once the approval is decided, denied or expires.
- At start, `corvid serve` removes kept files that no held request names and that are more than an hour old.

Without a data directory nothing changes: approvals and the requests they hold stay in memory, the file with them, and a restart loses them.

## What did not change

A held request already stored keeps its form. A file inside another value (a record with an `Upload` field) behind `@approval` is still refused by name, on both servers.
