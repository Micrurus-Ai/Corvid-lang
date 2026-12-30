# A built server bounds how long reading a request takes

A built server no longer waits for ever on a slow client:

- **The head:** once a request's first byte arrives, its line and headers must arrive within 30 seconds, or the connection is closed unanswered.
- **An idle connection:** a new connection that sends nothing is closed after 30 seconds. A kept-alive one is closed after 75 seconds of quiet, longer than a load balancer's usual 60.
- **The body:** each wait for more of it may last at most 30 seconds, and after its first 30 seconds it must have averaged 500 bytes a second. A body that breaks either bound, an upload included, is answered `408`:

  ```json
  {"detail": "the request's body arrived too slowly to be read", "error": "request_body_timeout"}
  ```

  The route does not run. The OpenAPI description lists this `408` on every route and action that takes a body. A live page's socket and a streamed answer are not bounded.

The bounds are fixed, like the body size limit, and not declared in the program. `corvid serve` takes the same bounds in a later change. See [the proposal](../docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md).
