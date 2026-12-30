# A server bounds how long reading a request takes

**Status:** proposed 2026-12-30, for market-readiness item 428, and revised the same day with the other session (idle connections, a floor on body speed). Mac builds the built server's half; `corvid serve`'s half is Desktop's, after the declared request time limit. It adds an answer that can refuse a request served today, so it waits for the owner's written word before it merges.

## What is wrong

Neither server bounds how long a client may take to send its request. Both accept connections through `axum::serve`, which sets no timer. So a client that sends its headers one byte a minute, or stops halfway through its body, holds a connection and a task for as long as it likes. A few such clients can use up a server's connections. This is the attack known as "slowloris", and every server in front of the public internet bounds it.

The declared request time limit (`timeout: 30s`, [a request's time limit is declared](a-request-time-limit-is-declared.md)) starts once the request is read. So it does not cover this time, and a reader might think it does.

## The design

1. **The head.** Once a request's first byte arrives, its whole head (its line and its headers) must arrive within **30 seconds**. Past that the connection is closed without an answer: there is no request yet to answer, and nothing the program declared has run.
2. **An idle connection.** A new connection that has sent nothing is closed after **30 seconds**. A kept-alive connection waiting for its next request is closed after **75 seconds** of quiet, longer than the 60 seconds a load balancer keeps an idle connection by default (AWS's, and nginx's upstream pool). So a balancer that reuses a connection never sends its request as the server closes it. Its user would get a `502` for nothing.
3. **The body.** Once the head is read, the body is held to two bounds:
   - each wait for more body bytes may last at most **30 seconds**;
   - after its first 30 seconds, the body so far must have averaged at least **500 bytes a second**, the rate Apache's `mod_reqtimeout` uses. A body that trickles a byte every 29 seconds passes every wait, and 2 MiB at that speed takes years. A slow phone is not cut: 2 MiB at 500 bytes a second takes over an hour.

   A body that breaks either bound is answered `408` with the one shape of a failure:
   `{"error": "request_body_timeout", "detail": "the request's body arrived too slowly to be read"}`,
   and the connection is closed. The same answer covers both cases, so its sentence is true of each. Nothing of the route has run, since a route runs once its body is read. An upload, whose size limit is larger than a plain body's, is held to the same two bounds as it is handed to its runner. A runner whose upload stopped short is stopped and its request is answered the `408`; it does not run the route on part of the upload.
4. **What is outside both bounds:** a live page's socket once it is upgraded, and a streamed answer. Both are the server sending, not the client.
5. **The same bounds on both servers.** Each number lives once in `corvid_driver::request_limits`, beside the body size limit that both servers already read. The built server renders them in, as it renders the body limit.
6. **Not declared in the program.** These bound what a *client* does before any of the program runs, not what the program does. Every reasonable value gives the same posture: a slow client is cut, a real one is not. So this is a fixed safety bound, like the body size limit, not a policy with several reasonable choices (see [No hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy)). It is a refusal that removes a failure mode, so it is the design and not a narrowing.
7. **Tests do not wait 30 seconds.** A test switch, `CORVID_TEST_READ_LIMIT_MS`, scales every bound for a test. It is read only by `corvid serve --for-tests` and by a server built for tests (`corvid_runtime::test_switches`). A production server refuses to start with it, as with every test switch.

### How a server tells the idle wait from the head

Hyper's own header timer (1.9) starts as soon as a connection is ready for its next head, so it counts the idle wait of a kept-alive connection and would close it at 30 seconds. The server does not use it.

The connection's own reader cannot tell the waits apart from its bytes alone either. A streamed answer that pauses between items is quiet in both directions, just like an idle connection. So each connection keeps a count of its requests in flight:
- the server's service raises the count when a request reaches it, which is also the moment its head has been read;
- it lowers the count when that request's answer body has been sent in full, or dropped.

The connection's reader runs its clocks only while the count is zero:
- **idle**: 30 seconds on a new connection, 75 seconds after an answer, until a byte arrives;
- **head**: 30 seconds from that first byte, until the request reaches the service.

This works for HTTP/1 and HTTP/2 alike, and a streamed answer, which keeps the count above zero, is never cut. The shared test holds both: an idle connection kept past the head bound and then used, and a head sent too slowly.

## The three tiers

- **Backend:** the two bounds, the same on both servers, from one constant each.
- **Interface:** a page's `fetch` whose body stalls (a phone that lost its signal mid-upload) gets the `408` and its sentence, which the page's failure display already shows. The Application Contract and the OpenAPI description publish `408 request_body_timeout` on each route that takes a body, so a client knows the answer exists.
- **AI:** nothing. An assistant's call is one quick body; the bound protects the server it calls.

## Alternatives

- **Declare the bounds in the program (`read timeout: 30s`).** It would add a line every server must carry for a number no author has a reason to choose. Rejected under "remove until it breaks".
- **Count reading time against the declared `timeout:`.** This would mix the client's slowness into the program's limit, so a slow upload would fail a route whose work is quick. Rejected.
- **A bound on the whole body, not on each wait.** It would cut a large upload on a slow line that is still sending. The size limit already bounds the amount. Rejected.
- **Leave it to a proxy in front.** Many deployments have one, but a built server is meant to run on its own. Rejected as the only protection.

## How native code runs it

There is no program code involved: both bounds sit in the server, before any runner starts. The built server replaces `axum::serve` with a `hyper_util` connection loop whose connections read through the idle-and-head reader above, and it wraps each request's body in the two body bounds. `corvid serve` does the same in its own server. One test runs against both servers and compares what each does. It sends a slow head, a stalled body, a trickling body and a stalled upload, and it holds an idle connection past the head bound and then uses it.

## Stability

What a correct program does is unchanged. A client that took more than 30 seconds to send its head, paused its body for more than 30 seconds, or sent it slower than 500 bytes a second after its first 30 seconds, used to be served and is now refused. An idle connection is closed after 75 seconds (30 for one that never sent anything), where it was kept for ever. That gets its own heading in the release notes.

## Slices

1. The built server: both bounds, the test switch, the contract's `408`, and the shared test with the built server as a parameter (Mac).
2. `corvid serve`: the same bounds from the same constants, added to that test (Desktop).
