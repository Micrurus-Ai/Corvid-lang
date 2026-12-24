# A built server holds an upload for approval

Slice 1 of [an approval holds an upload by its checksum](../docs/proposals/an-approval-holds-an-upload-by-its-checksum.md), readiness item 282.

## What was built

- `corvid_runtime::kept_uploads` (new). It owns the private `kept_uploads/` folder beside `held_requests.sqlite`:
  - keeping an upload in memory or moving in one held on disk;
  - the held form `{filename, content_type, size, sha256, kept}`;
  - reading a held upload back only after its SHA-256 matches;
  - the record an approved run is given, with empty content standing for the kept file.
- `held_requests`:
  - a `kept_uploads` table records which held request names which file;
  - `hold`, `carry`, `remove` and `forget` keep it, and delete a file once no held request names it;
  - `sweep_kept` removes, at start, unnamed files more than an hour old.
- The built server:
  - the runner marks an upload argument when it is kept for holding, keeps its file before writing the held row, and deletes the file if the row cannot be written;
  - the approve endpoint reads kept files back with their checksums checked, and a missing or changed file fails the run with the proposal's sentence;
  - the approved run holds the kept file as it holds a file on arrival (`HeldUpload::kept`, which never deletes the file);
  - the server checks at start that the folder can be made private, and sweeps it;
  - `route_runner.rs` no longer refuses the route.

## Decisions

- **Two checks, not one.** `unstorable` and `unholdable_entry_points` still refuse an upload, because `corvid serve` calls them. Letting an upload through there would make serve start with such a route, and serve would write the bytes inline. That would change what serve does, which this slice must not. The build calls `unholdable_by_a_server_that_keeps_uploads`. Serve switches to it in its own half (item 323).
- **A table, not a scan of the arguments.** A file is deleted when no row in `kept_uploads` names it. `carry` copies the rows, so the next step of a request keeps the file alive until the last step is decided.
- **An approved run always reads a kept file from disk**, also for a route without `disk_over_mb`. `bytes()` and `text()` give the same values either way, and the file is never read just to fill the record.
- **The proposal's example used `name` and `media_type`.** The held form uses the record's own field names (`filename`, `content_type`), which are the names the recording form already writes. One form, as the proposal requires.

## Found and filed

- A built server does not join a repeated request to the approval already waiting for it; `corvid serve` does (`QueueApprover::for_request`). The proposal's joining rule therefore applies to serve only until the built server joins. Filed as readiness item 304.

## Tested

- `kept_uploads` unit tests (4) and `held_requests` unit tests (5). They cover a kept file deleted when its request is decided and kept while a later step names it, a file re-held under the same id, and a sweep that spares a new file and a named one and removes an old unnamed one.
- `an_approval_holds_an_upload_by_its_checksum` (4, built server). It covers:
  - the held form and a private file;
  - the reviewer's view, with no kept name;
  - approving runs on the same bytes;
  - the trace has the checksum and no kept name;
  - a changed file refuses, the reason is recorded, and a denial deletes the file;
  - a file held on disk is moved in and read back;
  - the start sweep.
- The runtime, codegen and driver library tests; several_approvals_in_one_request, both upload tests, a_route_and_an_approval_refuse_alike, declared_approval_risk, a_built_server_is_ready_only_when_its_stores_answer and native_routes; the workspace check with all targets.

## Not tested

- `corvid serve`'s half. It is item 323, and the session that owns serve builds it. Until then the test runs on the built server only, and item 282 stays open.
- Copying a file held on disk into the kept folder when the two folders are on different file systems. The tests keep both under one data directory. The copy path is the fallback when a rename fails.
- Windows. The folder goes through `private_dir`, which has its own Windows tests; this test runs on Windows in the nightly run.
