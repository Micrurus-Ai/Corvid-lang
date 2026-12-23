# `corvid serve` takes a body too large to read before it answers

**What was wrong.** The Windows nightly run on `main` failed `a_body_too_large_is_answered_not_cut_off` with os error 10053, on the `corvid serve` half. Serve leaves the size limit to axum's body extractors. Past 2 MiB an extractor answers `413` and drops the body while the rest is still arriving, so the connection is closed under the client. Its next write fails, and on Windows the close is a reset that can lose the `413`. A built server already took and dropped the rest first (`drain` in `build/server_render.rs`). The test sent only 1 MiB over the limit, which fits in macOS's socket buffers, so it passed on macOS. With 5 MiB over, it failed on macOS too, on serve only.

**The fix.** A layer on serve's router, `serve_cmd/refused_body.rs`. For a request that declares a body over the limit and no larger than `REFUSED_BODY_DRAIN_BYTES`, the layer reads the body and hands each piece to the route. When the route answers `413`, the layer takes and drops what is still arriving, up to `REFUSED_BODY_DRAIN_BYTES` and `REFUSED_BODY_DRAIN_MILLIS`, the built server's own bounds from `corvid_driver::request_limits`. Then it sends the route's answer unchanged. A body declared larger is answered at once, as on the built server.

**What changes for a client.** No answer changes: the status, headers and body of the `413` are the route's own. The client is no longer cut off while it still sends, so it reads the answer.

**Design.** The alternative was replacing axum's limit with serve's own reader on every route. That would have changed every route's body reading, and serve's `413` answers with it, which is Desktop's area. The layer leaves every route's reading as it is and adds only the wait.

**Tested.**
- `a_body_too_large_is_answered_not_cut_off`, with the body raised to 5 MiB over the limit so macOS catches a server that stops reading. It failed on serve before the fix, reproduced on macOS earlier on 2026-12-23, and passes after.
- The other tests that send large bodies or uploads: `a_file_upload_is_received_alike_on_both_servers`, `a_large_upload_is_held_on_disk_alike_on_both_servers`, `native_routes` (30), `build_server` (5), `serve_smoke` (35), and serve's own unit tests (39).

**Not tested.** Windows was not run here; the nightly run is the proof. `serve_uploads_on_disk` ran no tests on this machine. Made with Desktop's agreement, since it is in `corvid serve`.
