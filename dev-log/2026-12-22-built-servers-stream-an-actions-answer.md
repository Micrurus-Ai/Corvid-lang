# Built servers stream an action's answer

[Proposal](../docs/proposals/built-servers-stream-an-actions-answer.md). One of the open parts of [native callers](../docs/proposals/native-callers.md).

**What was missing.** `corvid build --target server` refused an action that answers a `Stream<T>`. Such an action could run only under `corvid serve`.

**What.**

- The build marks a streaming action's entry as a stream, after checking that its items have a native JSON form. Native code already lowered an action's stream as it lowers a route's.
- The runner records the call when its stream opens, in serve's words. The sentence is now `corvid_public_json::STREAM_HAS_NO_SINGLE_JSON_FORM`, which serve's encoder gives, so both servers read it from one place.
- The server's stream path reads the call's activity line, and ends the entry when the run stops before its stream opens or runs past its time. It also relays a refusal with a status of its own (the answer envelope), such as `415`. A stream route never needed this.
- Refused by name: a stream action behind `@approval`, as a stream route behind `@approval` is.

**Found and filed.** Readiness 286: serve records a streaming call as succeeded before the stream is sent, so a stream that fails reads as succeeded. Both servers do this today, and both should record the call when its stream ends.

**Tested.**

- `an_actions_stream_is_sent_alike_on_both_servers` sends the same five calls to each server and checks the events, a browser's call, a refused input (`400`), a text body (`415`) and no sign-in (`401`). It also compares each person's record with times and ids taken out.
- `native_routes`' build-refusal test: the stream action is served, and the one behind `@approval` is refused by name.
- Not tested: a stream that fails part way (its record is the open weakness filed above), and Windows, which CI runs.
