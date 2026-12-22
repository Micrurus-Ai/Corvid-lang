# A stopped stream is logged as stopped

Readiness item 303, issue #1194.

**What was wrong.** Under `corvid serve`, when the person who started a run of a streamed action cancelled it part-way, the run's next call refused, the refusal reached the stream as an error, and `route_stream.rs` logged it where it met it, with `log_failure`: `POST /actions/<name> failed (...)`. The run and the person's record already said `cancelled` (#1187); a run that is not a stream already logged `POST /actions/<name>: stopped, because the person who started the run cancelled it` (#1178).

**Decisions.**

- The stream is told which run it belongs to (`route_stream_response` takes the run's `RunProgress`, `None` for a route or a plain call). When a stream stops short, `route_stream::stopped_short` logs the person's stop or the failure, and hands the end on to the record as before. The `failed` event the stream sends is unchanged.
- One rule decides "stopped by its person" for both the stream's record and the log: `action_runs::stream_stopped_by_person` (asked to stop, and the stream did not complete). `activity_log::stream_ends` had its own copy of the rule; it now calls this one, so the log and the record cannot disagree.
- One sentence: `action_runs::log_stopped` prints the line, and `stopped_response`, the place #1178 put it, now calls it.

**Found and filed.** Item 305: the test run before the fix showed the stop's own text, "parallel arm cancelled after a sibling failed (reversible boundary)". A person's stop reuses the error kind of a sibling's failure, so its words name a cause that did not happen.

**Tested.** See the pull request.
