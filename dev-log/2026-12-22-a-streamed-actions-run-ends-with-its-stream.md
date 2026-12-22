# A streamed action's run ends with its stream

Readiness item 289 (#1174), `corvid serve`'s half.

**What was wrong.** A run of an action (`Prefer: respond-async`, then `GET /runs/<run>` or `/runs/<run>/progress`) took its end state from what the action returned (`action_runs::ended_state`). For an action that returns `Stream<T>`, that is the stream itself, so the end state was `succeeded` whatever the stream then did. The run stayed `running` while the stream was read, because the run's task reads the whole reply before it ends the run, but then ended `succeeded` for a stream that failed, and a person's cancel that stopped the stream was lost, since a cancel does not override a run that "succeeded".

**Confirmed first.** `a_streamed_actions_run_ends_with_its_stream` (in `crates/corvid-cli/tests/serve_action_runs.rs`) failed before the change at its second case: a stream that failed after one item ended its run `{"state": "succeeded"}`. Its first case (a stream that completes, read while an item is held) passed before the change too: `running` while open, `succeeded` after. Its third case (a cancel mid-stream) was not reached before the change.

**What.**

- `corvid_runtime::activity::StreamEnded::run_state` maps how a stream ended to a run's state: completed `succeeded`, failed `failed`, caller gone `cancelled`. It sits beside `Execution::streamed`, the record's mapping, so a built server's runs use the same one when they exist.
- `serve_cmd/actions.rs`: the stream's one end hook (`route_stream::OnStreamEnd`, from #1170) now feeds the call's record and the run. It notes the end it heard, then writes the record as before. No second hook.
- A run's reply is read to its end before the run ends (`actions::settled`). For a stream, the state is then the end the hook heard. Transient runs (`action_runs::start`) and durable runs (`run_admitted_in_job`) both go through it. A plain call, which streams to its caller, does not.
- A person's cancel: the stream stops at its next model or tool call, ends `failed`, and the run's existing rule turns a cancelled run that did not succeed into `cancelled`, with its 499 result.
- `durable_runs.rs` used its own copy of the run's result limit; it now uses `action_runs::RESULT_LIMIT_BYTES` (own commit).

**Decisions.**

- *Vocabulary.* The run's own four states; `cancelled` already exists for runs. No new state.
- *Where the end is read.* After the reply is read, not in the hook itself: a run's final snapshot must go out after its result is stored (`action_runs::start`), and the cancel rule needs both.
- *An end never heard.* Read as `failed`: reading or dropping the reply always ends the stream through the hook, so this is a guard, not a path a test reaches.
- *The caller leaving.* A run's stream is read by the server, not by the person, so a follower closing `/runs/<run>/progress` does not end it, as for every run. The person stops it with a cancel.

**What the built half must match.** A built server gives no run receipts yet (`run_receipts_not_built`). When it does, a streamed run ends through `StreamEnded::run_state` from the same end its record is written with, and is `running` until then.

**Found.** A streamed run's `result` is the event stream as text, status 200 even when the stream failed, and is read to at most 8 MB, past which (read in the code, not tested) the stream is dropped and the run ends `cancelled` with a record saying the caller left. Filed as readiness item 293.

**Tested.** Listed in the pull request.

**Not tested.** A durable action that answers a stream; a stream past the 8 MB limit; a built server, which has no runs.
