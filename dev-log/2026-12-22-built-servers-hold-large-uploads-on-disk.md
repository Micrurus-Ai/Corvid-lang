# Built servers hold a large upload on disk

Slice 2 of [built servers take uploads](../docs/proposals/built-servers-take-uploads.md). Readiness item 282, its first half.

**What was missing.** `corvid build --target server` refused a route that declares `@upload(..., disk_over_mb: N)`. An app that takes files larger than it should hold in memory could run only under `corvid serve`.

**What.**

- The runner passes the route's `disk_over_mb` to the one reader both servers call (`upload_reading::read_upload`). A file past it is written to a private directory opened by `held_upload::UploadDir`, under the same rules serve keeps.
- Where that directory lives is one function both servers ask (`UploadDir::base`): `uploads` under the data directory, or a per-user directory without one. Serve's start-up now calls it, with no change in what it does.
- **The record did not change shape** (a change from the proposal's plan). A runner serves one request, so it holds at most one file, in a slot kept for the run. The record's content is empty for a held file, which is never empty. `bytes()` now asks the runtime, as `text()` already did, and the runtime reads the held file only then (`corvid_upload_bytes`, `corvid_upload_text`).
- A trace records the SHA-256 computed while the file was written, so the file is never read again to digest it.
- The sentence both tiers stop with when a held file cannot be read is one function (`HeldUpload::content`), which the interpreter now calls too.
- A run ends with `std::process::exit`, which drops nothing, so the runner registers a C `atexit` hook that removes the held file and its directory however the run ends. A runner that is killed leaves its directory to the next one's sweep, as serve's crash rule says.
- A file that cannot be stored is answered with serve's status and body, and its cause is logged.
- The server asks its runner before it listens whether the directory can be made private, and refuses to start, naming why, as serve does.

**Found and fixed.** The generated server refused any request whose `Content-Length` passed its 2 MB request cap before matching a route. So a slice 1 upload route declared `@upload(max_mb: 8)` answered a 3 MB file `413 body_too_large`, where `corvid serve` takes it. Slice 1's test sent no file over 2 MB. An upload route's body is now bounded by its own limit, which its reader enforces as the body arrives. This is in its own commit.

**Tested.**

- `a_large_upload_is_held_on_disk_alike_on_both_servers`:
  - A 3 MB file to routes that read `size()`, `bytes()` and `text()`, a 100-byte file that stays in memory, and a 9 MB file over the limit get the same answers from both servers, with the right sizes and digests.
  - No held file is left under either data directory after the requests.
  - Both traces record the same uploads with the held file's SHA-256, and neither holds its content.
  - Both servers refuse to start, naming why, when `uploads` under the data directory cannot be made a directory.
  - Before the cap fix, the built server answered the 3 MB requests `413`.
- The slice 1 upload pair test, with its build-refusal test for `disk_over_mb` removed, since that route now builds.
- Not tested: the built server's memory while a large file arrives (serve's `serve_uploads_on_disk` measures serve's, on Linux only); that a held file exists while its request runs; and Windows, which CI runs.
