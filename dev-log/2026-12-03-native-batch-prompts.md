### Native and WebAssembly builds compile `with batch` prompts (BR-5)

This was handed over by Desktop at the owner's request. Both builds used to refuse a program with a `with batch` prompt at compile time, so the whole program fell back to the interpreter, even when only a durable job reached the batch prompt. [Proposal](../docs/proposals/batch-requests.md#br-5-native-and-webassembly-builds).

**Now:**
- **Native (BR-5a).** `corvid_prompt_call_typed` takes a `batch` argument, and a batch call takes the runtime's batch path through `Runtime::call_llm_ref_batch_with_trace_rendered`: the intent journal, submit, find and check. Its refusals are the interpreter's own. Outside a durable job the call stops with the interpreter's message naming `corvid jobs enqueue`; it is never sent as an ordinary call.
- **WebAssembly (BR-5b).** A batch prompt imports from its own host namespace, `batchPrompts.<name>`, with the manifest kind `"batch prompt"` and its own TypeScript type. A host without it fails the call by name. A host's ordinary prompt function never receives it, so it is never answered at the ordinary price.

**Decisions:** the module cannot wait hours for a batch, so a WebAssembly host has to opt in by name; typically that is a server-side worker. Polling in-process for hours natively was rejected: a crash would lose the batch's place and could pay for it twice.

**Found and filed:** native durable jobs do not exist, so a native binary can never actually wait for a batch. That is filed as its own roadmap item, "Native durable jobs"; when it lands, the batch path waits natively with no change.

**Proof:** `a_program_with_a_batch_prompt_builds_and_runs_natively`; `a_batch_prompt_outside_a_job_is_refused_on_both_tiers_alike`, the same refusal on both tiers with no ordinary answer; and `emits_a_batch_prompt_as_its_own_host_import` (wasm: the loader calls only `batchPrompts`, plus types and manifest).
