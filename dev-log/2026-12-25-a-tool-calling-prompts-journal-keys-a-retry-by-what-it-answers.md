# A function-calling prompt's retry is journalled by what it answers

Readiness item 425, found with 421 (#1321).

**The question.** A function-calling prompt (a prompt with a function parameter, which the model may call) journals its own turns and function results in a durable job (`crates/corvid-vm/src/interp/prompt/journal.rs`), named by a SHA-256 fingerprint of its first request, not through `call_label`. #1321 made `call_label` name a `with repair N` retry by what it answers (the prompt's text and the refused reply), not by the words saying why the reply was refused, which #1311 changed. If a retry could reach the prompt's own journal, a job resumed across a rewording would ask the model again there.

**What was found.** It cannot. The combination compiles: the checker refuses nothing, and a function-calling prompt returns `String`, which a `with judged` guard can refuse, so `with repair N` does retry it. But the repair loop (`interp/prompt/cost.rs`) runs after `call_with_functions` has returned. The retry is sent through `call_llm_cacheable` (or `call_llm_batch`), without the functions and without a tool turn. The prompt's journal is opened once, from the first request, and never sees the retry's text. The runtime journals the retry as an ordinary model call through `call_label`, which already names it by what it answers.

**What changed.** No behaviour. A test and a comment hold the fact:

- `crates/corvid-driver/tests/a_function_calling_prompts_retry_resumes_from_the_job_journal.rs` runs a function-calling prompt with `with repair 1` and a `with judged` guard in a durable job. The first answer is judged below the floor and retried. The test checks that the prompt's own journal holds its two turns and nothing of the retry; that the retry is in the call journal under the name built from the prompt's text and the refused reply, with no word of why it was refused; and that the resumed job asks the model nothing again.
- The doc comment on `ConversationJournal` says a retry never comes there, and that a change that sends one there must name it through `RepairRetry::answers`.

**Native code.** By reading, not by a run: a built program does not run a function-calling prompt. Native codegen refuses a prompt argument with no native JSON form (`codegen-cl/src/lowering/prompt.rs`), a function value has none, and `ffi_bridge`'s prompt call never carries a tool turn. So there is no native journal of one to check. `ffi_bridge` was read only; nothing changed there.

**Found on the way** (in the PR body for the readiness list):

- A function-calling prompt's repair retry is sent without its functions and without the conversation so far: the model sees the prompt's text and its refused reply, not the function results it used. It answers blind to what it looked up. Stronger: send the retry as one more turn of the conversation, with the functions, journalled by the prompt's journal and named through `RepairRetry::answers`.
- The retry's text says "It failed schema validation" when a `with judged` guard refused the reply, which is not what happened.

## Tested

On Linux (WSL):

- `cargo test -p corvid-driver --test a_function_calling_prompts_retry_resumes_from_the_job_journal`: 1 passed.
- With `call_label` naming a retry by its exact text again (the behaviour before #1321, by making `retry_identity` return `None`), the same test failed: the retry was not under the name built from what it answers. Restored afterwards.

## Not tested

- The full corvid-driver, corvid-vm and corvid-runtime suites, parity and `verify --corpus`: left to CI.
- A journal written by a published release's binary.
- Native code: by reading only (above); no build was run.
- Windows and macOS.
