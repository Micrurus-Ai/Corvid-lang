# A request's time limit is declared in the program

**Status:** slice 1 built 2026-12-30, for readiness item 412: the grammar, the checker's warning and errors, `corvid upgrade`, the contract and the runtime's rule and words. It is held unmerged until both servers enforce the limit (slice 2), so a declared limit is never accepted without being kept. No objection to the grammar came in its day.

## What is wrong

A built server ends a handler that runs longer than `CORVID_HANDLER_TIMEOUT_MS`, which is 30 seconds unless the operator sets it. `corvid serve` has no limit at all. So the same program answers a slow model call on one server and fails it on the other.

A time limit is also a consequential policy with a hidden default, against the rule on hidden defaults:
- With too short a limit, a slow model call fails and its cost is spent for nothing.
- With no limit, a stuck call holds a runner for ever.

Which of those a program wants depends on the program, so the program should say.

## The design

A server declares how long a request may run, as a connector declares how long a call may take:

```corvid
server shop:
    timeout: 30s

    route GET "/stock" -> json Int:
        return 12

    route POST "/summaries" -> json String:
        timeout: 120s
        return summarize(body.notes)
```

1. **`timeout:` on a server** gives every route, action and page request of that server its limit. The clock starts once the request is read and stops when its answer starts. For a streamed answer, the limit covers reaching the first item and then each wait between items. So a stream that stalls after its first item is ended too, not left open for ever.
2. **`timeout:` as a route's or action's first line** replaces the server's for that one, as an operation's `timeout:` replaces its connector's.
3. **`timeout: none`** says there is no limit, written where a reader sees it.
4. **The values** are 1 to 3600 seconds, as for a connector, or `none`.
5. **A request past its limit** is answered `504` with `{"error": "request_timeout", "detail": "this request did not finish within its 30-second limit"}` on both servers, the one shape every failure is answered in. Its code is its own, apart from `handler_timeout`, which names a `try ... timeout` and the limit an operator set before a server declared one. (Settled while building slice 1: the first draft had the sentence as `error`, the only failure that would have had no code.) Its run is recorded as failed, with that sentence. The words come from one function in `corvid_runtime`, which both servers call.
6. **What a stop leaves behind.** The limit is a hard stop. The program is stopped between two steps, wherever it is, and nothing in it runs afterwards: no `try ... timeout` around the call it was in, and no clean-up of its own. A program can rely on three things:
   - an `atomic` block still open rolls back, so its writes are all made or none are;
   - an effect already sent stays sent (a payment that left is not called back), as with any failure;
   - the run's record names the last step that finished, from its trace, so a person can see how far it got.
7. **A request held for a person.** A request waiting on an approval or a confirmation is answered as held, and resumed when the person decides. Only running time counts: the clock runs up to the hold, stops while the request waits, and starts again from zero when it resumes. A person who takes a day to approve does not make the request late.
8. **A durable run is not a request.** A request sent with `Prefer: respond-async` is answered `202` at once. The limit covers reaching that answer, not the run that goes on afterwards. A run can already be cancelled. How long a run may work is a different question, whose right answer ranges from seconds to hours (a batch of prompts), so it gets its own declaration, filed as readiness 430, and not this one stretched. A job a schedule starts is also outside this proposal, for the same reason.
9. **Leaving it out** is a warning for the period [the stability page](../stability.md) gives: "this server sets no time limit for a request; write `timeout: 30s`, or `timeout: none` for no limit". After that it is a compile error. `corvid upgrade` writes `timeout: 30s` into a server that has none.
   During that period a program without the line behaves exactly as today: `corvid serve` sets no limit, and a built server keeps `CORVID_HANDLER_TIMEOUT_MS` and its 30 seconds. The warning is the only change.
10. **`CORVID_HANDLER_TIMEOUT_MS`** keeps working for the same period, with a warning at start naming the declaration that replaces it. After that, a server that finds it set refuses to start and names the declaration. It is retired through `corvid_runtime::retired_settings`, the one list of retired settings that both servers and `corvid doctor` read, as `CORVID_REQUIRE_AUTH` and `CORVID_RATE_LIMIT_REQUESTS` are. The roadmap line that names the undeclared 30-second limit and `CORVID_MAX_REQUESTS` is folded into this work when its slices land; `CORVID_MAX_REQUESTS` stays its own question there.

## Why `30s` is what `corvid upgrade` writes

A built server is what people deploy, and it ends a handler at 30 seconds today. So writing `30s` keeps every deployed program's answers. `corvid serve` gains that limit, and the release notes say so under their own heading. A program whose author wants `corvid serve`'s old behaviour writes `timeout: none`.

## Alternatives

- **No limit on either server.** This drops the built server's protection against a stuck call, and it is still a policy nobody declared. Rejected.
- **A limit only on the built server, set by the operator.** This is what exists. The same program then answers differently on the two servers, and the policy sits outside the source. Rejected.
- **`requests answered within: 30 seconds`.** It reads well, but it is a second spelling of what a connector already says with `timeout:`. One obvious way wins. Rejected.
- **`503` or `408` for a request past its limit.** `408` says the client was too slow to send its request, which is not what happened. `503` says the server cannot take requests now, and invites a retry that would only run out of time again. `504` is the status callers, browsers and proxies already read as "this took too long", and they already show it plainly. It is strictly the status of a gateway, but a built server is a gateway to its runners, and both servers should answer alike. `504` wins.
- **A limit per prompt call only.** Prompts already have `try ... timeout`, but a route can be slow for reasons other than a prompt. Rejected as the only control; it stays as the finer one.

## The three tiers

- **Interface:** a page whose request passed its limit is told so in words, and a form can show it. The Application Contract carries each action's limit, so the interface can say "this can take up to two minutes". The generated TypeScript client carries it in its types, so a caller can set its own client timeout above it.
- **Backend:** one declared limit, enforced alike on both servers, recorded in the run.
- **AI:** an assistant calling an action through MCP reads its limit in the action's description, and sees a typed failure, not a dropped connection, when it passes.

## Interpreter and native code

`corvid serve` runs the handler as a task and ends it at the limit. A built server already ends its runner at the limit; it reads the limit from the program and stops reading the environment. One test runs both servers on a route whose model call outlasts a `2s` limit. It compares the status, the body and the run's record. Further cases run on both servers alike: an `atomic` block open at the limit rolls back, a stream that stalls after its first item is ended, and a request held for approval past the limit's length still runs when approved.

## Out of scope, and filed

- **Reading a request.** The clock starts once a request is read, so a slow upload or a client that sends its headers slowly is outside it. Neither server bounds reading a request today. That is its own limit, filed as readiness 428, so that `timeout:` is not taken to cover it.
- **A durable run's working time**, readiness 430, as above.

## Launch scope

This is new grammar and a change in what `corvid serve` does, after the launch plan's scope was frozen. It is in anyway: it removes a difference between the two servers and a hidden default. Slice 1 changes nothing for a program without the line beyond the warning. The change gets its heading in the test developers' release notes.

## Stability

What a correct program does changes: under `corvid serve`, a request now has a limit once `corvid upgrade` writes it. This gets its own heading in the release notes, per the [stability page](../stability.md). Programs keep building through the warning period.

## Slices

1. The grammar, the checker's warning, `corvid upgrade`, and the Application Contract field. This is shared grammar, so it waits one working day.
2. Both servers enforce the declared limit with one runtime function for the words, held by the test above. Desktop builds `corvid serve`'s half; Mac builds the built server's, and retires the environment variable through the warning period.
3. After the warning period, omission becomes an error. This goes on the backend and AI roadmap with the release it lands in.
