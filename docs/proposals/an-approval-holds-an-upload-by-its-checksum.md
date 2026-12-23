# An approval holds an upload by its checksum

**Status:** proposed 2026-12-23. Nothing built. One design for both servers: the built server's half is market-readiness item 282, `corvid serve`'s half is item 323.

## The problem

A route that takes a file can ask a person before acting on it:

```corvid
server records:
    @approval(by: Role.Clerk)
    @upload(max_mb: 20, disk_over_mb: 4)
    route POST "/claims" body Upload<Pdf> -> String:
        approve FileClaim(body.name)
        return file_claim(body)
```

When the request reaches `approve`, the approval is queued and the request is held until a reviewer decides. It is held in `held_requests.sqlite`, the one store every Corvid server reads and writes, as its handler's name and its arguments in the public JSON of their types. Neither server holds an upload properly today:

- `corvid build --target server` refuses the route: "an upload behind `@approval` runs under `corvid serve` only for now".
- `corvid serve` holds it by accident. An upload in memory is written to the store with its contents as text. An upload held on disk is not written at all. No test covers either.
- The store itself refuses an upload (`held_requests::unstorable`, "an upload is not kept beside the approval store"), so a server with a data directory refuses to start with such a route.

So an app that asks a person before acting on a file cannot be built natively. Under `corvid serve`, it writes the file's bytes where nobody decided they would go.

## The design

**The held request names the file; it never carries the bytes.** When a request with an upload is held, the server keeps the file and holds the upload as its recording form plus where it is kept:

```json
{"name": "claim.pdf", "media_type": "application/pdf", "size": 1843921,
 "sha256": "9f2c…", "kept": "u-5k2q8w1r"}
```

- `name`, `media_type`, `size` and `sha256` are exactly the form the public JSON encoder already writes for an upload when it records one (`corvid_public_json::encode`, `upload`). It is one form, so a trace, the approver's page and the held store say the same thing.
- `kept` is the file's name in the kept-uploads folder: random, never the person's filename.

**Kept files live beside the held store, in the data directory.** The folder is `kept_uploads/` beside `held_requests.sqlite`.
- It is made private through `private_dir`, as the held-upload folder is: `0700` on Unix, an access list granting the server's user only on Windows. A server that cannot prove it private refuses to start.
- Each file is `0600` on Unix.

The temporary folder that `disk_over_mb` uses (`held_upload::UploadDir`) is not the place. That folder belongs to one process, and is removed at the next start when its server is gone. A held request outlives its process, and may be approved by another server sharing the data directory.

**Keeping.**
- An upload in memory is written to a new kept file.
- An upload already held on disk is moved into `kept_uploads/` when both folders are on one file system, and copied otherwise.
- The SHA-256 is the one computed while the upload was received, never computed again.

**The approved run reads the same bytes, or does not run.** When a reviewer approves, the held request is run again from its arguments, as today.
- An upload argument is read back from its kept file.
- Its SHA-256 is checked against the held one before the handler starts.
- A missing file, or one whose digest differs, refuses the run with "the file this request was held with is gone or changed". The run never goes ahead on other bytes. The refusal is recorded as the held request's last error, so the reviewer reads why.
- A file over the route's `disk_over_mb` threshold stays on disk for the run, as it would on first arrival. The handler reads it only when `bytes()` or `text()` is called.

**Deleted when the decision is final.** The held store owns the kept files of what it holds.
- Removing a held request deletes every kept file its arguments name: when it is decided, denied or expires (`HeldRequestStore::remove`, `held_requests::forget`).
- Carrying it to the next approval of the same request (`carry`) keeps them.
- At start, a kept file that no held request names, and that is older than an hour, is removed. A crash between keeping and holding therefore leaves nothing behind for long.

**Keeping comes before holding, and the sweep spares a new file.** A request is held in two writes: the kept file, then the store's row naming it. Two servers may share a data directory, so one server's start sweep can run between the other's two writes. Two orders were considered:

- *Row first, file after.* A reviewer could approve in the moment between the two writes. The run would then find no file and refuse a request that was about to be complete.
- *File first, row after, with an hour's grace in the sweep* (chosen). A file is always there before any row names it. The sweep removes only files no row names that were written more than an hour ago, far longer than the gap between two writes on one server. A file left by a crash is gone at the first start after that hour.

A row that names a missing file still refuses the approved run with the sentence above, so a file removed by hand is never run around.

**A request sent again while its approval waits joins it without a second copy.** Joining matches on the request as the approver sees it, and that names the file by its SHA-256. The same file sent again therefore joins the waiting request, and the new copy is dropped when its request ends.

**What the approver and the trace show** is the upload's name, media type and size, and its SHA-256. They never show its bytes, and never the `kept` name or any path into the data directory. `kept` is the store's own and is removed before the arguments reach the approver's page, the approval's JSON or a trace. The text comes from the same recording form on both servers, so it is the same text. The two-server test holds it: the approver's view of the request and the trace's record of the upload are compared on both servers.

## Who builds what

- **`corvid_runtime::held_requests`** (shared, built with the built server's half):
  - the kept-uploads folder and its privacy;
  - holding and reading an upload argument through the recording form plus `kept`;
  - the digest check;
  - deleting on removal and sweeping at start;
  - `unstorable` no longer refuses an upload.
- **The built server** (item 282):
  - the route runner keeps the upload when it holds the request;
  - the held run (`held_run_exports`) reads it back through the shared code;
  - `route_runner.rs` stops refusing the route.
- **`corvid serve`** (item 323, built by the session that owns serve):
  - its held arguments go through the same shared code instead of `value_to_json`;
  - an upload held on disk gets its arm.

## Alternatives considered

- **Hold the bytes in the store.** Rejected: a person's file would sit inside a database file kept for audits, with no rule for when it goes. It is also what `corvid serve` does by accident today.
- **Keep the file in the per-process upload folder.** Rejected for the reason above: it is swept when its process is gone, and a held request is not.
- **Make the person send the file again when the approval is decided.** Rejected: the built server runs an approved request itself, with no person waiting to send anything. It would also turn one request into two.
- **Name the file by its SHA-256 alone and share kept files between requests.** Rejected for now: two requests holding the same file would need counting before a delete. A random name per held request is simpler, and correct.

## Across the tiers

- **Backend:** a held request with a file survives a restart and is approved on either server, as a held request without one already is.
- **Interface:** the approver's page shows what was sent (name, type, size, checksum), and a refused run says why in a sentence.
- **AI:** an assistant may call an action that takes a file and is behind `@approval`. The person decides with the same page, and the agent's run waits as a request's does. Nothing about the file's contents reaches the approver or the agent unless the program shows them.

## Stability

Nothing that works today changes. A route that a built server refused now builds. A server with a data directory and such a route, which refused to start, now starts. A held request already stored keeps its form; one written by today's `corvid serve` with an upload's contents inline is read as before until it is decided.

## Slices

1. **The shared store and the built server** (item 282).
   - `held_requests` keeps, reads, checks and deletes upload files; `unstorable` stops refusing an upload.
   - The built server holds and re-runs an upload request.
   - Test: an upload route behind `@approval` on both servers. The file is held, the approver reads its name, size and checksum, and approving runs the handler on the same bytes, compared on both servers once serve's half lands. A kept file changed while held refuses the run. The kept file is gone once the approval is decided, and once one is denied. The approver's view and the trace show name, media type, size and sha256, and no `kept` name or path, alike on both servers. A start sweep spares a file newer than the grace period and no row, and removes one older than it.
2. **`corvid serve`** (item 323). Its held arguments go through the shared code, and the test from slice 1 runs on both servers.

Until slice 2 lands, the slice 1 test runs on the built server and says so. The checklist item stays open until both servers pass it (rule: done means both).

## Not in scope

- A file inside another value (a record with an `Upload` field) behind `@approval`. It is refused by name until a program needs it.
- Showing the file's contents to the approver.
