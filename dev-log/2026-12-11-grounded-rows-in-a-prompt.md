### A grounded value inside a prompt's argument is shown as the value it holds

**Why.** A bug found by the breadth test's fifth application (finding 20). An answer could not be recorded for a prompt that reads a grounded table: the question carried each row's provenance, with the millisecond it was read, so it was a different question on every run. The missing-answer message told the author to paste a line that could never match. The model was also sent that bookkeeping, and billed for it (finding 21).

**Cause.** The rule was written at the top of `interp/prompt/model_json.rs`: "A `Grounded<T>` argument is shown as its `T`. Its provenance stays with the runtime." Both tiers applied it to a grounded argument and not to a grounded value inside one. A `List<Grounded<Note>>` went to the public JSON encoder, whose form for a grounded value is `{"value": …, "sources": […]}`.

**A decision changed, knowingly.** A test from the native prompt work pinned the old behaviour on both tiers: "a grounded value inside a list or a record is shown to the model with its sources". That test was written to make the two tiers agree, and what they agreed on was whatever the interpreter then did. The old behaviour cannot stand: it makes recorded answers impossible for these prompts, contradicts the module's own stated rule, and spends the model's tokens on source lists. The test now holds the new rule, with the reason and the date beside it.

**What changed.**
- `corvid_public_json::encode_shown_to_a_model`: the public form, with a `Grounded` or `Uncertain` value written as the value it holds, at every depth, a record's fields included.
- The interpreter shows a prompt's arguments through it.
- Compiled code shows them through it too (`corvid_json_encode_shown_to_a_model`), where it used the `to_json` encoder. One function, so the two tiers cannot differ.

**Not changed.** What a route or `to_json` sends: a grounded value's public form keeps its sources. What a prompt returns: the answer is grounded by its inputs as before, and `cites ... strictly` checks it against the same text. What a trace records of a tool's result.

**Tested.** `recorded_answers_for_grounded_prompts`, both tests failing before the change and passing after: the question holds the row and none of `sources`, `timestamp_ms`, `retrieval` or the source's name; and the pasted line answers the next run and the one after, each reading the rows at another moment. The two-tier test, with its new expectation: a list of grounded values is a list of values, a record's grounded fields are its fields, on the interpreter and in a compiled binary alike. The other results are in the pull request.

**Changes an answer already recorded.** A recorded answer for a prompt with grounded values inside an argument was keyed by the old question and no longer matches. Such an answer could only have matched within the same millisecond, so none can be in use.

**Also changed for a model, by the same rule.** An `Uncertain` value inside an argument is shown as its value, without `{"value", "confidence"}` around it. The interpreter already did this for an uncertain argument itself.
