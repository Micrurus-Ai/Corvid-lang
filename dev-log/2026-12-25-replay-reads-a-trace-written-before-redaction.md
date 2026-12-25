# Replay reads a trace written before redaction

Readiness 465.

## What changed

- Replay now redacts each recorded event when it loads a trace (`ReplaySource::load`), with the
  same environment secrets it redacts the live call with. Both sides of every comparison are then
  in the same form.
- Before, only the live side was redacted (#1352). A trace written by an earlier release can hold
  a secret as it was given: a `corvid serve` run trace, a job trace or a `corvid test` trace from
  before #1348, or any trace with a secret inside a longer string from before #1352. Replayed with
  that secret set, the live call read `<redacted>` and the record held the secret, so replay
  stopped where it used to match. That broke the stability promise that data and traces written
  by an earlier release are read by every later one.
- The rewrite is the trace writer's own: `RedactionSet::redact_event` passes the event through
  `redact_event_line`, the function `JsonlTraceWriter::append` calls. A record that is already
  redacted comes back unchanged.
- A divergence message prints the recorded event. It now prints it redacted, so an old trace's
  secret is not shown from the recorded side either (#1352 covered the live side).
- Native replay reads the trace through the same `ReplaySource` (`RuntimeBuilder::replay_from`,
  set by `ffi_bridge/tokio_handle.rs`), so a built program gets this with no ffi_bridge change.

## Decisions

- Redact the whole trace once at load, not each compared field. Every comparison, every
  divergence message and every later reader of the recorded events then sees one form, and a new
  comparison cannot forget it.
- So a recorded result that held the secret is served as `<redacted>`, as it would be from a
  trace written today. An old trace then replays exactly as a new one of the same run. The open
  finding from #1352 (replay serves a result with an environment secret replaced and gives no
  warning) covers old and new traces alike.
- An event whose redacted form no longer reads as an event (a secret inside a field the schema
  fixes, such as an event's kind) is kept as recorded. A live call then differs from it, and replay
  stops loudly; it never matches by mistake.
- Divergence detection is not loosened: a different value still stops replay. A test holds this.

## Tested

- `corvid-runtime` unit tests:
  - `a_trace_written_before_redaction_replays_with_the_secret_set`: a trace written as an earlier
    release wrote it (the made-up secret `fake-old-trace-secret-123` left in the run's argument, a
    tool's `Bearer` argument, the tool's result and the run's result), replayed with the secret set
    in a test-only variable. It failed before the change (replay divergence at the run's start)
    and passes after.
  - `a_trace_written_before_redaction_still_diverges_on_a_different_value`: a different argument
    still diverges, and the message shows both sides redacted and never the secret.
  - `a_recorded_event_is_redacted_as_the_writer_redacts_it_and_only_once`.
- `cargo test -p corvid-runtime --lib`: 1059 passed, 2 ignored. The two replay tests were also run with the load-time redaction turned off: both failed at `prepare_run`.

## Not tested

- No end-to-end replay of an old trace through `corvid replay` or a built program. The native path
  uses the same `ReplaySource`, but no test shows it.
- Prompt calls (`replay_llm_call`) are covered by the same load-time rewrite but have no test of
  their own with an old trace.
- Load-time cost on a large trace with a secret set was not measured. With no secret set nothing
  is done.
