# Replay names a changed record type

Readiness 352 and 545, which describe the same gap. Proposal: [`docs/proposals/replay-names-a-changed-record-type.md`](../docs/proposals/replay-names-a-changed-record-type.md).

## What changed

A replay divergence over a prompt whose record return type changed now names both records:

```text
prompt `extract` returns `Order`, and the trace recorded it returning `Invoice`: its return type changed since the recording
```

Before, it showed the two records' JSON shapes, cut at 160 characters, because a record's schema carries no name.

- `corvid_prompt_format::prompt_reply_type_name` names the reply type as its author wrote it. It sits beside `prompt_reply_schema`, so both engines name the type by one rule, and it names nothing where there is no schema.
- `LlmRequest` and `LlmRequestRef` carry `output_type`. The interpreter sets it where it sets the schema (`route_dispatch.rs`, `cost.rs`, `voting.rs`). Code generation embeds the name as static text beside the schema and passes it to `corvid_prompt_call_typed` and `corvid_prompt_stream_open`, which set it on every request they build: the plain call, the stronger model's retry, an ensemble's members, and a function-calling conversation. Every function-calling and repair turn is built from the request through `as_ref()`, so those carry the name too.
- `TraceEvent::LlmCall` records `output_type`, optional, written only when there is one.
- `replay::reply_type::change` names both types when each side has a name or is plain text. Otherwise, for a trace written before names were recorded, it describes both by shape, as before. It never says "unknown".

## Decisions

- **The name is part of no match.** Replay still compares the schema only. A record renamed with the same fields asks the model the same thing, and replays. The name is also kept out of the prompt cache's fingerprint, the job journal's call identity and the recorded-answer keys, so a cache, journal or trace made before this still answers.
- **Beside the schema, not inside it.** A `title` in the record's schema would change what every provider is sent, and would make every earlier trace diverge. Rejected, as the proposal records.
- **Both names, or neither.** Mixing a name on one side with a shape on the other was considered. Desktop asked for today's message when only one side has a name, and the proposal said the same, so that is what ships.

## Tested

- `replay_notices_a_prompts_changed_return_type`, 4 tests. The two new ones run the same programs on the interpreter and as a built program. Each records `Invoice`, names `Order` and `Invoice` when the record changes, replays the same program from a trace written without names, describes a change against that trace by shape, and replays a record renamed with the same fields.
- `reply_type` unit tests, with a new one for names, an old trace and a rename. `the_reply_types_name_is_part_of_no_fingerprint` for the prompt cache.
- Runtime lib 1125, trace schema, prompt format, vm lib, codegen `replay_native`, `replay_differential` and `record_native`, and driver `native_prompt_streams`.

## Not tested

- A streamed prompt's divergence over a changed item record. The name is passed on the stream's open and recorded by the same function, but no test replays a changed stream.
- An ensemble's or a stronger model's retry divergence. Both set the name; neither has a replay test.
- Windows and Linux.

## Found on the way

Nothing new filed.
