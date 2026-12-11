### A grounded row inside a prompt's argument is shown as the row

**Why.** A bug found by the breadth test's fifth application (finding 20). An answer could not be recorded for a prompt that reads a grounded table: the question carried each row's provenance, with the millisecond it was read, so it was a different question on every run. The missing-answer message told the author to paste a line that could never match. The model was also sent that bookkeeping (finding 21).

**Cause.** The rule was already written at the top of `interp/prompt/model_json.rs`: "A `Grounded<T>` argument is shown as its `T`. Its provenance stays with the runtime." `to_model_json` applied it to a grounded argument and not to a grounded value inside one. A `List<Grounded<Note>>` went to the public JSON encoder with its declared type, and the public form of a grounded value is `{"value": …, "sources": […]}`.

**What changed.** The value is encoded by its type as a model is shown it: `Grounded`, `Tainted` and `Uncertain` removed around the type and around what its lists, options, results, maps and search results hold. The encoder already reads the value inside a wrapper where the type it is given is plain.

**Not changed.** What a route or `to_json` sends: a grounded value's public form keeps its sources. What a prompt returns: the answer is grounded by its inputs as before, and `cites ... strictly` checks it against the same text.

**Tested.** `recorded_answers_for_grounded_prompts`, both tests failing before the fix and passing after: the question holds the row and none of `sources`, `timestamp_ms`, `retrieval` or the source's name; and the pasted line answers the next run and the one after, each reading the rows at another moment. The interpreter's, the driver's and the related command-line tests: see the pull request.

**Not tested, and narrow.**
- A record whose own field is declared `Grounded<T>`: the field is still written with its sources. Containers are covered; a field is not.
- Compiled programs have their own encoder for a prompt's arguments (`ffi_bridge/typed_json.rs`), which writes sources too. Tables run on the interpreter, so the case that found this cannot reach it, but a tool that returns a list of grounded values to a compiled prompt may. Not checked.

**Changes an answer already recorded.** A recorded answer for a prompt with grounded values inside an argument was keyed by the old question and no longer matches. Such an answer could only ever have matched within the same millisecond, so none can be in use.
