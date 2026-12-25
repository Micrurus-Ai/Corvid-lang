# Function-calling prompts run in native code

Readiness item 437, slice 2 of [function-calling prompts in native code](../docs/proposals/function-calling-prompts-in-native-code.md). Slice 1 (#1373) moved the conversation into `corvid_runtime::prompt_functions`; this slice lets a built program drive it.

## What changed

- **The loop is driven a turn at a time.** `Conversation` opens a conversation, asks the model, reads what came back (an answer, or a turn of calls already checked) and records each result. Two drivers share it: `converse` for the interpreter, which awaits each function, and `converse_blocking` for native code. Native code waits by blocking on the runtime, so a function the model calls cannot run inside a future that is itself being blocked on; the turn-at-a-time shape keeps the function between model turns, outside any future.
- **Native code builds a table of the functions.** One row per function: its definition (built with `corvid_prompt_format::schema_for`, as the interpreter's is), its arity, how to read each argument, an adapter, and the function value. The adapter calls the value by the ordinary function-value convention and writes the result with `public_json`, the same writer the interpreter's `to_model_text` uses.
- **Arguments are read with the interpreter's rule.** `typed_json::native_answer_from_model_reply` applies the same model-reply rule and the same ignoring of unknown fields as `from_model_json`.
- **Cost is the interpreter's.** A tool turn's spend is recorded by the runtime's dispatch, as every native model call is, and a model with no price is charged the prompt's declared cost through the same rule as the interpreter's `prompt_call_cost`.
- **The trace is the same.** A function argument is written as `{"arity":N,"tag":"closure_opaque_sentinel"}` on both engines.
- **`MUST_RETURN_STRING` moved to `corvid-ast`**, so the checker, code generation and the runtime all refuse with the one constant.

## Refused by name, for now

- A function held in a local, a field or a parameter: native code takes a function by name or as a lambda (334).
- A function-calling prompt inside a durable job: native code has no engine-neutral journal name yet (336, slice 3).

Both refusals happen at build time with the reason, and `corvid run` names the interpreter as the tier that runs them.

## Found and made stronger

- **A lambda under a returned prompt answer was refused in native code.** The lifting pass's walker did not pass through `UnwrapGrounded`, out of step with the outage plan it follows. Fixed in its own commit, with `a_lambda_given_to_a_prompt_in_a_return_is_native`, which fails before and passes after.
- **Item 338**, filed for Desktop's finding: a refused `Float` to `Int` conversion in a built program cannot name the method or the value.

## Three-tier answers

- Backend: the same functions, limits and refusals run in a built server as under `corvid serve`.
- Interface: nothing changes; a page calling an action that uses such a prompt sees the same answer from either.
- AI: a model sees the same definitions, ids and results from both engines, so a recorded conversation reads the same.

## Tested

- `a_function_calling_prompt_runs_alike_on_both_engines` (2 tests): the same program under `corvid run` and as a built binary gives the same answer and the same model calls (definitions, history, function results), and the same exit code and words for an unknown function, an invalid argument, a repeated id and a ninth call.
- `corvid-runtime --lib` 1062, `corvid-driver --lib` 308 (two new native-ability tests), all of `corvid-codegen-cl`, all of `corvid-vm`, and `cargo check --workspace --all-targets`.

## Not tested

- A real model provider: the both-engines test uses the mock adapter.
- `with batch` turns in native code: the shared loop runs them, but no native test drives one yet.
