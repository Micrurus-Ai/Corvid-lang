# A streamed action is recorded when its stream ends

`corvid serve`'s half of readiness item 286 (#1169). The item was filed by the built server's session on its branch `built-servers-stream-an-actions-answer`, which is not on `main` yet, so it is not ticked here; that session ticks it with the built server's half.

**What was wrong.** `corvid serve` recorded a call to an action that returns `Stream<T>` the moment the action handed its stream over, as `succeeded` with `{"public": "a stream has no single JSON form"}`. A stream that then ended `failed`, or that its caller left, still read as succeeded, and the record said nothing of what was sent.

**What.** The record stays `pending` while the stream is sent, and is written once, when the stream ends.

- One shared constructor, `corvid_runtime::activity::Execution::streamed(ended: &StreamEnded, items_sent: u64, at_ms: u64) -> Execution`, with `StreamEnded::{Completed, Failed { detail: String }, CallerLeft}` and `CALLER_LEFT`. Serve calls it; a built server's runner calls it from the end of its stream, so both write the same record.
- `serve_cmd/route_stream.rs` takes an optional end hook. It is told how the stream ended and how many items were handed to the connection: before the `completed` or `failed` event is sent, or, when the stream is dropped before either because the caller went away, as `CallerLeft`. A route's stream passes no hook.
- `serve_cmd/actions.rs` leaves a stream's record for that hook (`activity_log::stream_ends`) and records every other outcome as before. Undo of a reversible run's changes is offered as before.
- The activity panel (`activity-history.js`) says how many items were sent, and "Stopped: ..." for `cancelled`.

**Decisions.**

- *Outcome names.* `succeeded` and `failed` are the record's own words. For the caller leaving, `cancelled`: it is the word a run's state already uses for a run stopped before it ended (`docs/reference/action-runs.md`), and the stream is in fact dropped and its producer stopped. `failed` was rejected: nothing failed, and an assistant would read a failure the action did not have. `succeeded` was rejected: the person was not sent the whole answer.
- *Count field.* `items_sent`, on `succeeded`, `failed` and `cancelled`, only for a streamed call, so a reader can tell a stream of three from one of none. It counts items handed to the connection; one handed over just before the caller left may not have arrived.
- *The public note.* Dropped. A streamed `succeeded` carries `"result": null`: the stream has no single answer, and `items_sent` says what was sent, which the note did not. Keeping `result` (as `null`, not absent) means every reader of `result` still finds the field. A record written before this reads back unchanged (unit test).
- *While it runs.* `pending`, the record's existing word for a call not yet ended; no new `running` status.
- *The failure.* `{"public": <the failed event's detail>}`, the shape any other run that did not answer is recorded in.

**Found.** A streamed action's run (`action_runs::ended_state`) is marked `succeeded` as soon as the action returns, before its stream is sent; filed as readiness item 289, found by reading, not tested.

**Tested.**

- `crates/corvid-cli/tests/a_streamed_action_is_recorded_when_it_ends.rs`: a real `corvid serve`, three calls: a stream of three items (`succeeded`, `result: null`, `items_sent: 3`), one that fails after two (`failed`, the `failed` event's sentence, `items_sent: 2`), and one that never ends, read while it is sent (`pending`) and then left by its caller (`cancelled`, the reason, `items_sent` at least 1); one record per call. It failed before the change (the first stream read `succeeded` with the old note and no count) and passes after.
- `corvid-runtime` unit test `a_streamed_call_is_recorded_by_how_its_stream_ended`: the three JSON forms, an ordinary call with no count, and an old record reading back unchanged.
- The rest is listed in the pull request.

**Not tested.** The activity panel's new wording in a browser. A built server: its half is the other session's, and it was not built here.
