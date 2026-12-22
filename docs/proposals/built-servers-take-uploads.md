# Built servers take uploads

**Status:** proposed 2026-12-22 by the Mac session; slice 1 built 2026-12-22. No grammar change.

A route that takes `body Upload<Format>` runs under `corvid serve`. A built server refuses the whole program: "an upload runs under `corvid serve` only for now". Native code has no `Upload` value at all (`lowering/agent.rs` refuses the type). So an app that takes a photo, a receipt or a recording cannot be deployed natively.

## The program

```corvid
type Receipt:
    name: String
    size: Int

server files:
    @upload(max_mb: 5, mime: "image/png")
    route POST "/avatars" body Upload<Png> -> json Receipt:
        return Receipt(name: body.filename(), size: body.size())
```

Both servers must give the same answers:
- a PNG part answers `200` with the receipt;
- a part of another media type answers `400 unsupported_media_type`, naming the accepted types;
- a file over the limit answers `400 upload_too_large`;
- a request with no boundary or no file part answers `400 invalid_upload`.

The handler reads the upload with `filename()`, `content_type()`, `size()`, `bytes()` and `text()`, with the same results on both servers.

## The design

- **One reader of a multipart upload.** Serve's `serve_cmd/upload_body.rs` reads the first file part, checks its media type against the route's accepted set, enforces `max_mb`, and holds a file past `disk_over_mb` on disk. That logic moves to `corvid_runtime::upload_reading`. It is generic over a stream of byte chunks and returns either the received upload (filename, content type, size, and the bytes or the held file) or a refusal (status, code, sentence). Serve calls it with the request's body stream and turns the result into its `Value`, as now. The route runner calls the same function with its standard input. The move is a pure move first, and needs the serve side's agreement because `upload_body.rs` is serve's file.
- **The runner reads the upload.** The generated server hands the request's body to the runner's standard input, as it does for every body. Today it reads the whole body first, capped at the server's request limit. An upload route's cap is instead the route's `max_mb` plus room for the multipart framing, written into the server's route table, so the reader, not the cap, gives the `upload_too_large` answer. Slice 1 keeps the read-then-hand-over path, which holds no more in memory than serve does without `disk_over_mb`. Slice 2 streams the body to the runner as it arrives, which its memory bound needs. The server passes the `content-type` header to the runner so the boundary can be read. A refusal leaves the runner with `ANSWER_EXIT` and serve's body.
- **An `Upload` in native code is a record.** Codegen lowers `Upload<F>` to a record with `filename: String`, `content_type: String`, `size: Int` and `bytes: Bytes`. The runner builds that record through the body plan that already reads a record from JSON. `filename()`, `content_type()`, `size()` and `bytes()` lower to field reads. `text()` calls a runtime function that decodes the bytes as UTF-8 the same way the interpreter does. The interpreter's `UploadText` is moved to call that same function, so the decoding has one source.
- **The trace records the same thing.** A run's recorded arguments replace an upload with its name, type, size and SHA-256 on serve. A built server records the same four: the public JSON encoder writes an `Upload` record that way for a reader that records (`ValueReader::upload_digest`), and the digest is `corvid_runtime::upload_reading::upload_sha256_hex`, which the interpreter calls too. Found while building: without this, a built server's trace held the file's whole content.

## Slices

1. **Uploads held in memory.** Built 2026-12-22. Two changes from the plan above, found while building it: the server streams an upload route's body to the runner in this slice, not slice 2, because reading it whole first would answer a file far over the limit `413` where `corvid serve` answers `400 upload_too_large`; and an upload behind `@approval` is refused by name too, until what an approval holds of an upload is decided with the serve side. Everything above, for routes without `disk_over_mb`. A route that declares `disk_over_mb` stays refused at build by name: "an upload held on disk runs under `corvid serve` only for now". That is a narrowing, and slice 2 widens it.
2. **Uploads held on disk.** Built 2026-12-22, with one change from the plan below, found while building it. The record's shape did not change: a runner serves one request, so it holds at most one file on disk, and keeps it for its run. The record's content is then empty, since a held file is never empty, and `bytes()` and `text()` ask the runtime, which reads the held file only then. The plan was: the runner holds a file past the threshold with `held_upload::UploadDir`, in the same private directory rules serve uses. The native record then carries the held file's path instead of the bytes, so a held file is never read just to fill the record: `bytes()` and `text()` read it through the runtime only when called, as the interpreter's `upload_content` does. This changes the record's shape from slice 1, which is why slice 1's record is internal to native code and named nowhere in the contract. Serve's memory test (`serve_uploads_on_disk`) gets a built-server twin.

## Alternatives

- **The generated server parses the multipart body and hands the runner JSON.** That would be a second reader of a multipart upload, in generated code, and the server would have to buffer or hold the file itself. Rejected under single source of truth.
- **Hold every built-server upload in memory, ignoring `disk_over_mb`.** That would silently break the memory bound the author declared. Rejected: refuse by name until slice 2.
- **Give native code an opaque upload handle with runtime calls for each method.** More runtime surface than a record, and `size()` or `filename()` would cost a call. The record reuses the plan reader native code already has. A handle may still be right for slice 2's held file, and that slice decides.

## Three tiers

- **Backend:** the route's accepted media types and limit come from the one declaration the contract publishes, so the built server enforces exactly what the interface's file picker was told.
- **Interface:** a form's file picker works against either server with the same refusals, so its messages need no second case.
- **AI:** nothing new. An assistant does not upload files through actions today.

## Out of scope

- Several files in one request. Both servers take the first file part today.
- Streaming an upload into the handler. Both servers give the handler the whole file.

## Native code

Designed for both from the start: the reader is runtime code both servers call, and the native value is a record native code already knows how to read and write.
