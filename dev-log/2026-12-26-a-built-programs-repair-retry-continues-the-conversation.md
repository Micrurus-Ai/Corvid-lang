# A built program's repair retry continues the conversation

Readiness item 433, the native half. Desktop built the interpreter's half and the shared loop in #1405.

## What changed

- `corvid_prompt_call_typed` (`ffi_bridge/prompt_exports.rs`) holds the request, the program's functions and the conversation for every attempt at a stage.
  - The first attempt opens the conversation with `converse_blocking_and_keep`.
  - Each `with repair N` retry calls `converse_blocking_again`, with the refused answer, whether its type or its judge refused it, and the same feedback words as before.
  - So a built program's retry is the conversation's next turns, with the functions offered and every result they gave, as on the interpreter.
- The functions are read from the program's table once per stage, before its first attempt. Before, they were read inside the first attempt. A function with no name still fails the call before any model call.
- A prompt without functions retries as before, with `prompt_repair_rendered`'s text.

## Decisions

- **The refused answer is carried to the next attempt, never rebuilt.** Both places that refuse (the judge, the decoder) set `attempt_rendered` for a plain prompt and `refused` for the conversation, side by side. One loop serves both kinds of prompt.
- **The test uses a judge, not a type.** A function-calling prompt must return `String`, so its type never refuses an answer. A judge that refuses the first answer is what makes a retry.

## Found on the way

- 362, filed: the project board drops a press made while its last refresh is still running, without a word. Desktop agreed it is a bug.

## Tested

- New `a_repair_retry_continues_the_conversation_on_both_engines` (`corvid-cli`). The program has a function-calling prompt with `with repair 1` and a judge. The scripted model looks a stock up, gives an answer the judge refuses, and the retry is accepted.
  - On the interpreter and as a built binary it checks the same output and the same model calls, in the same order with the same arguments.
  - It also checks that the retry's history is assistant, tool, assistant, user: the lookup's result, the refused answer, and "A judge refused it: …". The function is offered again.
  - Without the native change, the test fails at "the conversation differs between the engines".
- The other three tests in that file pass.
- `corvid-driver`:
  - `a_repair_retry_replays_by_what_it_answers` and `replay_notices_a_prompts_changed_return_type` both build binaries; they could not run on Desktop's machine.
  - `a_function_calling_prompts_retry_resumes_from_the_job_journal`, `batch_prompts`, `prompt_results` and `native_prompt_json` also pass.
- `corvid-runtime` lib, and `cargo check --workspace --all-targets`.

## Not tested

- A durable job whose conversation holds retry turns, resumed as a built binary. The conversation's journal is the shared one, so the retry should be read back, not asked again, but no test resumes one natively.
- No live provider was sent a retry turn from a built program.
