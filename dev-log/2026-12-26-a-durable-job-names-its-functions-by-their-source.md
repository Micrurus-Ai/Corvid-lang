# A durable job names a prompt's functions by their source

Readiness item 336: slice 3 of [function-calling prompts in native code](../docs/proposals/function-calling-prompts-in-native-code.md). The decision and the alternatives weighed are in the proposal's "Decided for slice 3", which is this change's first commit.

## What changed

- **One hash, taken while lowering.** `corvid_ir::source_hash` is SHA-256 over text with `\r\n` read as `\n`. Lowering is given each file's source: a module's from its `ResolvedModule`, the root's from the driver (`lower_with_modules(.., Some(source))`, or the new `lower_from_source`). Each `IrAgent` and each `IrExprKind::Lambda` carries `source_hash`. Lowering without source leaves it `None`.
- **Both engines name a function by it.** `prompt_functions::journal_name(source_hash, captures)` is the one rule. The interpreter reads the hash from the closure, which carries it. Native code reads it from the table of function value names, whose JSON is now `{"names", "source", "captures"}`.
- **One rule for what a lambda captures.** `free_locals` moved unchanged from the outage lift into `corvid-ir`. Both engines ask it. The interpreter used to refuse any lambda made where any local was in scope, because its closure keeps the whole scope. Now a lambda written next to a local it does not read runs in a durable job on both engines.
- **Old names are a read fallback.** The interpreter also gives the debug text of each body, as earlier releases wrote it, with the new `source_hash` field taken back out of any nested lambda. When the new name holds nothing and the old one holds turns, the conversation goes on under the old name to its end, so one conversation is never split across two names.
- **Native code refuses an old-name job by name.** A turn written under the new name carries `"named": "source"`. With no old name to try, a job holding an unmarked conversation turn is refused with "this job's conversation was saved by an earlier release of Corvid…". A `with batch` turn, whose label is longer, does not count.
- **A function with no source is refused in a durable job**, never named by a guess.
- The native refusal of every durable function-calling prompt is gone.

## Found

- **Native code named the conversation with no model and no position.** It passed the prompt's declared model, empty when the runtime's default answers, and `(0, 0)` for the call's position, so its name could never match the interpreter's. The first cross-engine test passed only by accident: the built program started the conversation again and the one scripted reply happened to be the answer. The journal's identity now uses `Runtime::answering_model` for both engines, and the native prompt call takes the call's start and end (two new parameters after the function table). The test now also checks that both engines' turns are under one name.
- **346:** a changed helper does not rename the conversation of a function that calls it. Filed.

## Tested

- `corvid-driver --test a_durable_function_calling_prompt_resumes_on_either_engine` (4): a conversation the interpreter began, three function results saved, is finished by a built program asking only the last turn, under one name. A conversation a built program finished is read whole by the interpreter. A capturing lambda is refused alike. A lambda next to a local runs on both, served one answer.
- `corvid-runtime --lib prompt_functions` (9), including the new journal-name tests: turns are marked, a conversation under an earlier name goes on under it, native code refuses an earlier release's turn, a batch turn is not taken for one.
- `corvid-ir --lib` (53, including the hash's line-ending test), `corvid-runtime --lib` (1085), `corvid-vm` (all groups), `corvid-codegen-cl --lib`, `corvid-driver --lib` (318), `a_function_calling_prompts_retry_resumes_from_the_job_journal`, `native_durable_jobs`, `a_function_calling_prompt_runs_alike_on_both_engines`, `cargo check --workspace --all-targets`.

## Not tested

- A real job saved by an earlier release. The fallback is held at the journal's level with a name standing in for the old debug text; no test runs an earlier release's binary.
- The old-name text for a body holding a nested lambda: the field is taken out of the debug text by a string rule, read but not run.
- A function from an imported module given to a durable prompt: its hash comes from the module's own source by the same code, but no test gives one.
