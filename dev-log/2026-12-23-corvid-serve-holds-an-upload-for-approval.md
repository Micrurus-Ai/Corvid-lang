# `corvid serve` holds an upload for approval

Readiness items 323 and 282 (serve's half). Design: [an approval holds an upload by its checksum](../docs/proposals/an-approval-holds-an-upload-by-its-checksum.md).

**What was wrong.** With a data directory, `corvid serve` refused to start when a route or action behind `@approval` took an upload: its held arguments went through `corvid_vm::value_to_json`, which would have written the file's bytes into `held_requests.sqlite`, so the store refused the type. A built server already held such a request by its checksum (#1229).

**What changed.**

- Serve's held arguments for an upload parameter now go through `corvid_runtime::kept_uploads`, the code a built server uses. A file in memory is written to a new kept file; a file held on disk (`disk_over_mb`) is moved in with the SHA-256 computed while it arrived. The held request names it by its recording form plus `kept`. If the row cannot be written, the kept file is deleted again.
- The approved run reads each kept file back with `read_back_all`, which checks the SHA-256 first. A missing or changed file refuses the run with the shared sentence, recorded as the held request's last error; the run never goes ahead on other bytes. The file is given to the handler as an upload held on disk (`HeldUpload::kept`), read only when `bytes()` or `text()` is called.
- The store already deletes kept files when a request is decided, denied, expired or forgotten. Serve's start now runs `sweep_kept`.
- One rule for what can be held: `held_requests::unstorable` and `unholdable_entry_points` are now the rule of a server that keeps uploads, and both servers (serve's start, `corvid build`) call them. The second, upload-refusing variant is gone.
- Serve names a request for joining (`request_identity`) with an upload as its recording form, through `held_requests::identity_input`. Before, an upload in memory would have been named by its bytes, base64, in `approvals.sqlite`. The same file sent again still joins, and is not kept twice (serve did not hold a joined request already).
- `upload_body::upload_value` is the one constructor of a handler's `Upload` value, for a request and for an approved run's kept file.

**Without a data directory.** Approvals and held requests stay in memory, the upload as it arrived (its bytes, or its file in the server's own upload folder). Nothing is written to `kept_uploads/`. A restart loses both. A test holds this.

**Decisions.**

- Only upload arguments change encoding. Every other held argument keeps serve's lossless encoding, so a request held by an earlier release still reads back. No stored request holds an upload: both servers refused one.
- The digest is checked when the approved run starts, not when the held request is read, so a changed file gets the same answer on both servers (`500`, approval still pending, last error set), not `409 approval_changed`.

**Tested.**

- `an_approval_holds_an_upload_by_its_checksum` now runs every case on `corvid serve` and on a built server and compares them: what the reviewer is shown (JSON and the list), the trace's records of the file, the approved run's answer, the refusal of a changed file, the denial deleting it, a large file moved in from the upload folder, the start sweep, and the same file sent again joining once (with no copy of its bytes in `approvals.sqlite`). Seen failing first: before the change, the four data-directory tests failed at serve's start. The in-memory case passed before and after: it records what serve already did.
- `cargo check --workspace --all-targets`, the held-request and approval tests listed in the pull request.

**Not tested.** A request held by one server and approved by the other in a shared data directory. The join test's check that `approvals.sqlite` holds no copy of the bytes was added after the identity change, so it was not seen failing.
