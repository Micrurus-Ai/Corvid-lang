# A built server bounds how long reading a request takes

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A built server used to read a request for as long as its client took. Now:
- a head must arrive within 30 seconds of its first byte;
- a connection that sends nothing is closed after 30 seconds, and a kept-alive connection after 75 seconds of quiet;
- a body may wait at most 30 seconds for its next bytes, and after its first 30 seconds must average 500 bytes a second.

A slow head is closed without an answer. A slow body, an upload included, is answered `408` with `{"detail": "the request's body arrived too slowly to be read", "error": "request_body_timeout"}`, and the route does not run. The OpenAPI description lists this `408` on every route and action that takes a body.

## Who is affected

A client that sends its request slower than these bounds, such as a load test written to trickle, or a connection held open idle for longer than 75 seconds. A browser or a phone on a slow line is not: 2 MiB at 500 bytes a second takes over an hour. No program changes.
