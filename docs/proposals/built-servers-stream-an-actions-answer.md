# Built servers stream an action's answer

**Status:** built 2026-12-22 by the Mac session. No grammar change. One of the open parts of [native callers](native-callers.md).

An action may answer a `Stream<T>`. `corvid serve` sends it as Server-Sent Events in the one stream protocol (`chunk`, `completed`, `failed`), as it sends a route's stream, and records the call when the stream opens. `corvid build --target server` refused such a program: "an action that answers a stream runs under `corvid serve` only for now".

## The program

```corvid
agent count(n: Int) -> Stream<Int>:
    for i in [1, 2, 3]:
        yield i + n

action watch(from: Int) -> Stream<Int> requires authenticated:
    return count(from)
```

Both servers must give the same answers: the events, a refused input (`400`), an input sent as a type the action does not read (`415`), a call with no one signed in (`401`), and the same record at `/__activity`.

## The design

- **The runner already streams.** Native code lowers a handler that returns a stream to `corvid_route_streamed`, an action's as a route's. The runner's table marks the action's entry as a stream, so the server answers it through the path a stream route takes.
- **The record, in serve's words, from one place.** When the stream opens, the runner records the call as serve does: succeeded, with `{"public": "a stream has no single JSON form"}`. The sentence becomes `corvid_public_json::STREAM_HAS_NO_SINGLE_JSON_FORM`, which serve's encoder already gives, so the two cannot drift. A reversible run's changes so far are offered for undo, as on any answer.
- **The server's stream path learns what an action needs.** It reads the line that names the call's activity entry, and ends the entry if the run stops before its stream opens. It also relays a refusal that carries its own status (the answer envelope), which a stream route never needed.
- **Narrowed, by refusing:** a stream action behind `@approval` is refused by name at build, as a stream route behind `@approval` is.

## Alternatives

- **Record when the stream ends.** Stronger, and filed as readiness 286 for both servers. Doing it on the built server alone would make the two servers' records disagree.

## Three tiers

- **Interface:** a page that calls a streaming action reads its events from either server.
- **AI:** an assistant reading `/__activity` sees the same record from either server; readiness 286 makes that record say how the stream ended.

## Out of scope

A stream behind `@approval`, a stream answer kept for a retried call, and a run receipt for a stream.
