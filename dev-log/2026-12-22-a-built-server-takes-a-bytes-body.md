# A built server takes a `Bytes` body

**What.** A route declared `body Bytes` runs on a built server, where it was refused ("a `Bytes` body runs under `corvid serve` only for now"). The handler gets the request's bytes exactly as they arrived, whatever their media type, as under `corvid serve`. This is what GitHub's webhooks send, so with verified webhooks on built servers, a `verified github(...)` route with a `Bytes` body now builds too.

**How.**
- **The table.** Codegen's runner table marks the body as `bytes`.
- **The server.** The generated server reads such a body as it reads any other.
- **The runner.** It builds the value through the route's decode plan from the bytes' JSON form, their canonical base64url text. That is the form native code holds a `Bytes` in, written by `corvid_crypto::Bytes::to_base64_url`, the code the interpreter uses. So no second conversion was written.

**Alternatives.** I considered a runtime export that makes a native `Bytes` from raw bytes. It would be a second way to build the value, next to the decode every other body uses. The plan already builds it, so I didn't write one.

**Tested.** `a_bytes_body_arrives_alike_on_both_servers` sends four bodies to both servers: six bytes that are not UTF-8, JSON sent as JSON, an empty body, and a PNG header. Each answers each with the same length and SHA-256. Before the change, the build refused the program.

**Also.** The verified webhook test now sends a genuine and a changed GitHub delivery with a `Bytes` body to both servers, which answer alike.

**Not tested.** A body near the server's size limit. Both servers share the same limit constant, but no test sends one to both. Linux and Windows run in CI.
