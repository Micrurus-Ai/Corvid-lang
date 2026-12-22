# Built servers stream an action's answer

[Proposal](../docs/proposals/built-servers-stream-an-actions-answer.md). One of the open parts of [native callers](../docs/proposals/native-callers.md).

**What was missing.** `corvid build --target server` refused an action that answers a `Stream<T>`. Such an action could run only under `corvid serve`.

**What.**

- The build marks a streaming action's entry as a stream, after checking that its items have a native JSON form. Native code already lowered an action's stream as it lowers a route's.
- The call's record waits for its stream, as #1170 made `corvid serve`'s do. The runner counts the items it writes and ends the record with `Execution::streamed` just before the last event, so a caller who has read `completed` finds the record ended. A `failed` event's sentence is the record's.
- The server's stream path reads the call's activity line. It ends a record the runner could not: `cancelled` with the items it relayed when the caller leaves, `failed` with the sentence the caller was sent when the runner stops without a last event, and as any run's when the run stops before its stream opens or runs past its time. It also relays a refusal with a status of its own (the answer envelope), such as `415`. A stream route never needed this.
- Refused by name: a stream action behind `@approval`, as a stream route behind `@approval` is.

**Found and fixed.**

- Readiness 286: a streamed call was recorded as succeeded before its stream was sent. Desktop fixed serve in #1170, and this PR fixes the built server the same way, closing 286.
- An action or route whose own body uses `yield` built, then failed when called with "internal compiler error: `yield` outside a streaming agent's body". The route runner called the handler's body directly, where any other call to a streaming agent opens its stream. The runner now opens it the same way (`entry::emit_traced_agent_call_results`). Before the fix, the pair test's `fail_after_two` and `keep_counting` actions failed on the built server.

**Tested.**

- `an_actions_stream_is_sent_alike_on_both_servers` sends the same calls to each server and checks the events, a browser's call, a refused input (`400`), a text body (`415`), no sign-in (`401`) and a stream that fails after two items. It compares each person's records with times and ids taken out: succeeded with three items, and failed with the event's sentence and two items. On each server it then opens an endless stream, checks the record is pending, leaves, and checks the record ends cancelled with at least one item.
- `native_routes`' build-refusal test: the stream action is served, and the one behind `@approval` is refused by name.
- Not tested: a runner that crashes mid-stream without a last event, which Corvid source cannot cause (the server's path for it is the one the division by zero takes on the built server, where the runner stops without writing `failed`); and Windows, which CI runs.
