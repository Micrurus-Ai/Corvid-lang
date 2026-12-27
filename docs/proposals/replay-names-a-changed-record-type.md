# Replay names a changed record type

Readiness 352 and 545, which describe the same gap.

## The problem

Replay compares the schema a prompt's reply was asked for with the one the trace recorded (`corvid_runtime::replay::reply_type`). When the two differ, it stops with a divergence that names the prompt and both types. A type with variants is named, because its schema carries its name. A record's schema carries no name, so the message shows the record's JSON shape, cut at 160 characters:

```text
prompt `extract` returns the shape {"type":"object","properties":{"total":{"type":"number"},"lines":{"type":"array",...,
and the trace recorded it returning the shape {"type":"object","properties":{"number":{"type":"string"},...
```

What the author needs is:

```text
prompt `extract` returns `Order`, and the trace recorded it returning `Invoice`: its return type changed since the recording
```

## The design

The name of the reply type travels beside its schema and is recorded next to it.

1. **One function names the reply type.** `corvid_prompt_format::prompt_reply_type_name(return_ty, types)` gives the name a person wrote, such as `Order`, `List<Order>` or `Stream<Order>`, or nothing for plain text. It sits next to `prompt_reply_schema`, which every tier already calls, so both engines name the type by one rule.
2. **The request carries it.** `LlmRequest` gains `output_type: Option<String>`.
   - The interpreter sets it where it sets `output_schema` (`corvid-vm`, `prompt/route_dispatch.rs`, `cost.rs`, `voting.rs`).
   - Native code embeds the name as static text at code generation, as it embeds the schema. It passes the name to the two runtime entry points that read the schema: `corvid_prompt_call_typed` and the streamed prompt's open.
3. **The trace records it.** `TraceEvent::LlmCall` gains `output_type: Option<String>`, written only when there is one. A trace written before this has none and reads as before.
4. **Replay still matches by schema, and only the message uses the names.** Two records with the same fields under different names still replay as the same, because the model is asked the same thing. When both the live call and the trace have a name, the divergence names both. Otherwise it describes them as it does today.

## Alternatives considered

- **A `title` in the record's schema.** It needs no new field, but it changes what every provider is sent, and not every provider is known to accept it. It also makes every trace recorded before the change diverge, because its schema has no `title`. That breaks the promise that traces written by an earlier release are read by every later one. Rejected.
- **Look the recorded name up in the live program.** A renamed type is no longer in the live program, which is exactly the case the message is for. Rejected.
- **Wrap the schema and the name in one value in the trace.** It changes what `output_schema` holds, and every reader of it would have to tell the two forms apart. A separate optional field is plainer. Rejected.

## Three tiers

- **Backend:** replay, the trace and both engines' requests carry the name.
- **Interface:** nothing changes. Replay is a developer's tool.
- **AI:** a coding assistant reading a replay divergence gets the type names it can look up in the program, not JSON to match by hand.

## Stability

The trace gains one optional field. Old traces read as before, and every later release reads the new field ([what may change](../stability.md): data and traces written by an earlier release are read by every later one). No program's answer changes. Only a replay divergence's message names a record where it showed its shape.

## Slices

1. One slice, on both engines together: the naming function, the request field, the trace field, native code passing the name, and the message. Test: the existing `replay_notices_a_prompts_changed_return_type`, with a record pair (`Invoice` to `Order`) added, on the interpreter and as a built program. Each must name both records.

The interpreter's part (`corvid-vm`) is in the other session's area. It is a few lines that set the new field, and that session is told before it is built.

Out of scope: naming the type in other messages that print a schema.
