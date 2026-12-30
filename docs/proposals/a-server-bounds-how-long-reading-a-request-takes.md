# A server bounds how long reading a request takes

**Status:** proposed 2026-12-30, for market-readiness item 428. Mac builds the built server's half; `corvid serve`'s half is Desktop's.

## What is wrong

Neither server bounds how long a client may take to send its request. Both accept connections through `axum::serve`, which sets no timer. So a client that sends its headers one byte a minute, or stops halfway through its body, holds a connection and a task for as long as it likes. A few such clients can use up a server's connections. This is the attack known as "slowloris", and every server in front of the public internet bounds it.

The declared request time limit (`timeout: 30s`, [a request's time limit is declared](a-request-time-limit-is-declared.md)) starts once the request is read. So it does not cover this time, and a reader might think it does.

## The design

1. **The headers.** A request's whole head (its line and its headers) must arrive within **30 seconds** of the connection opening, or of the previous answer's end on a kept-alive connection. Past that the connection is closed without an answer. There is no request yet to answer, and nothing the program declared has run.
2. **The body.** Once the head is read, each wait for more body bytes may last at most **30 seconds**. A body that stops arriving for longer is answered `408` with the one shape of a failure:
   `{"error": "request_body_timeout", "detail": "the request's body stopped arriving for 30 seconds"}`,
   and the connection is closed. Nothing of the route has run, since a route runs once its body is read. A body that keeps arriving, however slowly, is never cut: the size limit (`REQUEST_BODY_LIMIT_BYTES`, 2 MiB) already bounds how much there is.
3. **The same bound on both servers.** Both numbers live in `corvid_driver::request_limits`, beside the body size limit, which both servers already read. The built server renders them in, as it renders the body limit.
4. **Not declared in the program.** These bound what a *client* does before any of the program runs, not what the program does. Every reasonable value (10 to 60 seconds) gives the same posture: a slow client is cut, a real one is not. So this is a fixed safety bound, like the body size limit, not a policy with several reasonable choices (see [No hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy)). It is a refusal that removes a failure mode, so it is the design and not a narrowing.
5. **Tests do not wait 30 seconds.** A test switch, `CORVID_TEST_READ_LIMIT_MS`, read only by `corvid serve --for-tests` and a server built for tests (`corvid_runtime::test_switches`), shortens both bounds. A production server refuses to start with it, as with every test switch.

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

There is no program code involved: both bounds sit in the server, before any runner starts. The built server replaces `axum::serve` with a `hyper_util` connection loop that has a timer and the header bound, and wraps each request's body in the per-wait bound. `corvid serve` does the same in its own server. One test sends a slow head and a stalled body to both servers and compares what each does.

## Stability

What a correct program does is unchanged. A client that took more than 30 seconds to send its head, or paused its body for more than 30 seconds, used to be served and is now refused. That gets its own heading in the release notes.

## Slices

1. The built server: both bounds, the test switch, the contract's `408`, and the shared test with the built server as a parameter (Mac).
2. `corvid serve`: the same bounds from the same constants, added to that test (Desktop).
