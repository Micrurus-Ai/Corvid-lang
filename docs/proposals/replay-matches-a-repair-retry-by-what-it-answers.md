# Replay matches a repair retry by what it answers

Readiness item 409, found with 313 (#1311).

## The problem

A prompt with `with repair N` whose reply does not fit its type, or that a judge scores below its floor, is asked again. The text of that retry is written by one function, `corvid_runtime::prompt_repair_rendered`, on the interpreter and in a built program:

```text
{the prompt's text}

Your previous response was:
{the refused reply, as JSON}

It failed schema validation: {why it was refused}
Respond again, matching the required schema exactly.
```

(Since readiness item 435, a reply a `with judged` guard refused is retried with "A judge refused it: {why}" and "Respond again, with an answer the judge will accept." in place of the last two pieces. The reader accepts both, and the matching below does not depend on which.)

Replay checks every model call against the recording by its prompt name, model, arguments and this text. "Why it was refused" is the decoder's words, and #1311 changed them ("at `age`: expected a number between 0 and 150, found 969" became "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)"). So a trace recorded on an earlier release of a call that was retried stops replaying at the retry, with a divergence, though the program and the model's answers are the same. The [stability promise](../stability.md) says a trace recorded by any release from 0.2.0 on replays on every later one.

## What decides a retry

A retry is asked because of what came before it, all of which replay already holds:

- the same prompt call: prompt name, model and arguments, compared as for any call;
- which retry it is: the trace is read in order, so the first retry follows the first reply and the second the second;
- the prompt's own text, which a change to the program changes;
- the reply that was refused. In a replay this is the recorded reply, given back to the program, so it is the same unless the program changed what it asks.

Why the reply was refused follows from the reply and the prompt's declared type. The words that say why are a description, and they belong to the release that wrote them.

## The design

Replay reads a recorded retry and the live retry back into their parts, with the inverse of the function that writes them, and compares the parts:

- the prompt's text, exactly as any call's text is compared (with the same line-ending and retrieval-time allowances);
- the refused reply, as a JSON value;
- not the words of the refusal.

A call whose text is not a retry, on either side, is compared exactly as now: nothing changes for any other prompt. A retry whose prompt text or refused reply differs still stops the replay.

The writing and the reading live in one file, `crates/corvid-runtime/src/prompt_repair.rs`, built from the same three pieces of fixed text, so the two cannot drift. `prompt_repair_rendered` keeps its signature and stays at `corvid_runtime::prompt_repair_rendered`.

How the reading works: the text must end with the closing line; the refused reply is one line of compact JSON (a JSON value written without spacing never holds a raw line break); the prompt's text is everything before the first "Your previous response was:" marker whose remainder reads as a reply and a refusal. Both sides are read the same way.

**Old traces.** Nothing is added to the trace, so every trace written by any release reads as before, and an old trace of a retried call now replays on this one. A future change to the fixed text of the retry (not the refusal) must keep reading the old form; the file says so where the text is written, and a test holds a retry in the text releases up to now have written.

**Native code.** A built program replays through the same `ReplaySource` (`ffi_bridge/tokio_handle.rs` builds it from `CORVID_REPLAY_TRACE_PATH`), so the change reaches it with no change to native code or the bridge. One test replays the same edited trace on the interpreter and as a built binary.

## Three tiers

- Backend: a recording made before a wording change keeps replaying, so a team can keep a library of recorded runs as regression tests across releases.
- AI: the words a model is told can be improved, as #1311 did, without costing every recording of a repaired call. A coding assistant that asks for a replay gets a divergence only where the program or the model's answers changed.
- Interface: nothing yet, because a retry's text is never shown on a page.

## Alternatives

1. **Compare without the repair text (this design).** Reads each side into the prompt text, the refused reply and the refusal, and leaves the refusal's words out. Needs no change to the trace, so old traces gain at once, and no change to either engine's prompt loop.
2. **Compare a normalised refusal.** Pull the place and the rule out of the words ("at `age`: ..." and "`age`: ..., which `between(0, 150)` refuses)") and compare those. Rejected: it parses prose that changes by design. The old words do not name the rule at all, so an old trace could only be compared by place, and every future rewording would need a new parser. A third copy of what the decoder knows, in replay, is what the single-source rule forbids.
3. **Record a repair key.** Add an optional `repair` field to `llm_call` with the retry number and the refusal as data (its path and rule), compare that, and fall back for traces without it. Stronger in one case: a program whose declared rule changed so that the same reply is refused for a different reason. Rejected for now: both engines' prompt loops would have to carry the decoder's refusal as data instead of text (a change to the decoder, to the interpreter's loop and to native code's), and old traces, which have no key, would still need alternative 1. The case it adds is a changed return type, and replay does not notice a changed return type for any call, retried or not; that is filed below as its own item, which would cover retries too.

## What this does not cover

- Replay does not compare a prompt's declared return type for any call, so a program that changes it replays the recorded answer. Filed for the readiness list.
- Recorded answers (`answers/`, `llm/recorded.rs`) are keyed by a prompt's rendered text, so a recorded answer for a retry is keyed by the old words too, and a durable job's record of a model call (`runtime/job_journal.rs`) is labelled by the same text, so a job resumed across a rewording asks the model again at a retry. Both could read a retry with the same `RepairRetry::read`; filed for the readiness list.
