# A request's time limit is declared in the program

**Status:** proposed, for readiness item 412. Not built. The grammar is shared with the interface side, so this waits one working day for objections before it is built.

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

1. **`timeout:` on a server** gives every route, action and page request of that server its limit, from the moment the request is read to the moment its answer starts. A streamed answer's limit covers reaching its first item.
2. **`timeout:` as a route's or action's first line** replaces the server's for that one, as an operation's `timeout:` replaces its connector's.
3. **`timeout: none`** says there is no limit, written where a reader sees it.
4. **The values** are 1 to 3600 seconds, as for a connector, or `none`.
5. **A request past its limit** is answered `504` with `{"error": "this request did not finish within its 30-second limit"}` on both servers. Its run is recorded as failed, with that sentence. The words come from one function in `corvid_runtime`, which both servers call.
6. **Leaving it out** is a warning for the period [the stability page](../stability.md) gives: "this server sets no time limit for a request; write `timeout: 30s`, or `timeout: none` for no limit". After that it is a compile error. `corvid upgrade` writes `timeout: 30s` into a server that has none.
7. **`CORVID_HANDLER_TIMEOUT_MS`** keeps working for the same period, with a warning at start naming the declaration that replaces it. After that, a server that finds it set refuses to start and names the declaration.

## Why `30s` is what `corvid upgrade` writes

A built server is what people deploy, and it ends a handler at 30 seconds today. So writing `30s` keeps every deployed program's answers. `corvid serve` gains that limit, and the release notes say so under their own heading. A program whose author wants `corvid serve`'s old behaviour writes `timeout: none`.

## Alternatives

- **No limit on either server.** This drops the built server's protection against a stuck call, and it is still a policy nobody declared. Rejected.
- **A limit only on the built server, set by the operator.** This is what exists. The same program then answers differently on the two servers, and the policy sits outside the source. Rejected.
- **`requests answered within: 30 seconds`.** It reads well, but it is a second spelling of what a connector already says with `timeout:`. One obvious way wins. Rejected.
- **A limit per prompt call only.** Prompts already have `try ... timeout`, but a route can be slow for reasons other than a prompt. Rejected as the only control; it stays as the finer one.

## The three tiers

- **Interface:** a page whose request passed its limit is told so in words, and a form can show it. The Application Contract carries each action's limit, so the interface can say "this can take up to two minutes".
- **Backend:** one declared limit, enforced alike on both servers, recorded in the run.
- **AI:** an assistant calling an action through MCP reads its limit in the action's description, and sees a typed failure, not a dropped connection, when it passes.

## Interpreter and native code

`corvid serve` runs the handler as a task and ends it at the limit. A built server already ends its runner at the limit; it reads the limit from the program and stops reading the environment. One test runs both servers on a route whose model call outlasts a `2s` limit. It compares the status, the body and the run's record.

## Stability

What a correct program does changes: under `corvid serve`, a request now has a limit once `corvid upgrade` writes it. This gets its own heading in the release notes, per the [stability page](../stability.md). Programs keep building through the warning period.

## Slices

1. The grammar, the checker's warning, `corvid upgrade`, and the Application Contract field. This is shared grammar, so it waits one working day.
2. Both servers enforce the declared limit with one runtime function for the words, held by the test above. Desktop builds `corvid serve`'s half; Mac builds the built server's, and retires the environment variable through the warning period.
3. After the warning period, omission becomes an error. This goes on the backend and AI roadmap with the release it lands in.
