# A built server bounds how long reading a request takes

Readiness 428. A built server read a request's head and body for as long as the client cared to take. A client that opened connections and sent a byte every few seconds held each one open for ever, and a body sent a byte at a time held its request, its connection and, for an upload, its runner. Nothing the program declared had run yet, so no `timeout:` the program writes could reach it.

The design, its alternatives and the three tiers are in `docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md`. This entry is the built server's half (slice 1). `corvid serve`'s half is Desktop's (slice 2), and it adds `Server::Serve` to the shared test.

## What changed

- **`crates/corvid-driver/src/request_limits.rs`:** each bound once, beside the body size limit both servers read: the head 30 s from its first byte, an idle connection 30 s new and 75 s kept alive, each body wait 30 s, and after 30 s a floor of 500 bytes a second. Also the `408` answer's code and sentence, and the test switch's name.
- **`crates/corvid-driver/src/build/read_bounds_template.rs` (new), rendered by `read_bounds_render.rs`:** the built server's connection loop. It replaces `axum::serve` with `hyper_util`'s builder.
  - Each connection reads through a reader that runs the idle and head clocks only while the connection has no request in flight. The service raises that count when a request arrives, and the answer body lowers it when it is sent or dropped, waking the reader.
  - Each body is read through a layer that holds the two body bounds.
  - Hyper's own header timer counts a kept-alive connection's idle wait, so it would cut a load balancer's reused connection at 30 s. It is not used.
- **`crates/corvid-driver/src/build/server_render.rs`:**
  - `read_body` says whether a body was too large or too slow, so the five places that read one answer `413` or `408` themselves and the request log records the right status.
  - An upload that arrives too slowly says so before its runner's input closes, so the server stops the runner (`HandlerError::BodyTooSlow`) and answers the `408`. An action call's entry ends with the same sentence.
  - `CORVID_TEST_READ_LIMIT_MS` is refused at start outside a server built for tests.

## Tested

`crates/corvid-cli/tests/a_slow_request_is_refused_alike_on_both_servers.rs`, with five tests, all passing on the built server:

- a slow head is closed unanswered;
- a connection that sends nothing is closed;
- an idle kept-alive connection outlives the head bound, is used, and is then closed past 75 (scaled) seconds;
- a stalled body and a trickling body are each answered `408`, and a body sent at once is answered `200`;
- a stalled upload is answered `408`, and one sent at once is answered `200`;
- the switch is refused outside tests.

Also run and passing: `corvid-driver --lib` (379), and the two upload tests both servers already share.

## Not tested, and open

- `corvid serve` is not held yet. Its half is Desktop's, so the shared test runs on the built server only for now.
- The test does not show the runner of a stalled upload being stopped, as opposed to refusing its short body. The server's log shows a `408` with no refusal passed on from the runner.
- The Application Contract and OpenAPI do not publish the `408` yet. Doing so changes `corvid serve`'s `/openapi.json`, so it waits for Desktop's word on which half carries it.
- The test program declares no `timeout:` because `main` does not have it yet. The line goes back in after the time limit lands.
- HTTP/2 shares the in-flight count, but the test speaks HTTP/1 only.
