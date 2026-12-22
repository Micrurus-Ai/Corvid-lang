# Built servers take uploads

[Proposal](../docs/proposals/built-servers-take-uploads.md), slice 1. Roadmap item U4.

**What was weak.** A route that takes `body Upload<Format>` ran only under `corvid serve`. Native code had no `Upload` value, and `corvid build --target server` refused the whole program.

**What.**

- **One reader.** Serve's multipart reader moved to `corvid_runtime::upload_reading`, as a pure move agreed with the serve side. It reads the first file part, checks it against the route's media types and limit, and holds a file past `disk_over_mb`. Serve and a built server's runner both call it. `UPLOAD_FIELDS` and `UPLOAD_TYPE_ID` in `corvid-types` name the record's fields once.
- **Native code holds an `Upload` as a record.** Codegen rewrites the type into a record before lowering, as it does for `Response`. `filename()`, `content_type()`, `size()` and `bytes()` lower to field reads. `text()` calls `corvid_upload_text`, which uses the same lossy UTF-8 read the interpreter now calls.
- **The server streams the upload.** The generated server hands an upload route's body to the runner as it arrives, after one line giving the request's media type. Reading it whole first would have answered a file far over the limit with `413`, where serve answers `400 upload_too_large`.
- **The runner builds the record.** It reads the upload with the shared reader and builds the record through the body's decode plan. A refusal gets serve's 400 body.
- **Refused by name.** A route that declares `disk_over_mb` and an upload behind `@approval` are still refused at build (readiness item 282).

**Found and fixed while building.** A built server's trace recorded the uploaded file's whole content in its run's arguments, because the recorded JSON form wrote the record as it is. Serve records the file's name, type, size and SHA-256. With the serve side's agreement, the public JSON encoder now asks its reader for an upload's digest (`ValueReader::upload_digest`). The native reader gives one in the recorded form only. The digest is `upload_reading::upload_sha256_hex`, which the interpreter now calls too. Nothing had been pushed with the leak.

**Tested.**

- `a_file_upload_is_received_alike_on_both_servers` runs one program on both servers and compares status and body for nine requests:
  - a text file;
  - a field before the file;
  - bytes that are not UTF-8;
  - an empty file;
  - another media type;
  - a file one byte over the limit;
  - a file 300 KB over it;
  - no file part;
  - no boundary.

  It also checks that both traces record the same uploads, and that neither trace holds a file's content anywhere. A second test checks that a route holding uploads on disk is refused at build by name.
- The library tests of corvid-public-json, corvid-codegen-cl, corvid-runtime, corvid-vm, corvid-types and corvid-driver pass.
- The built-server and serve suites in corvid-cli: see the PR.

**Not tested.** Windows and Linux (CI runs them). Uploads held on disk on a built server, which are refused.
