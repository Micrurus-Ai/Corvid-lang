# A repair retry continues the conversation, with its functions

Market-readiness item 433, found with 425 (#1325). The interpreter's half and the shared runtime; the native half is Mac's, in `prompt_exports.rs`.

## What was wrong

A function-calling prompt with `with repair N` ran its conversation to an answer, and only then, in the interpreter's repair loop (`corvid-vm/src/interp/prompt/cost.rs`), retried a refused answer: as a fresh model call with the prompt's text, the refused reply and why it was refused, and no functions. The model could not see what its functions had returned, so the retry answered without the facts the first answer was built on.

## What changed

- **`corvid-runtime/src/prompt_functions/mod.rs`.** The loop is now a method of `Conversation` (`until_answered`, `until_answered_blocking`), and a conversation can be kept and continued:
  - `converse_and_keep` / `converse_blocking_and_keep` return the answer and the conversation;
  - `converse_again` / `converse_blocking_again` add the refused reply as the model's turn and `prompt_repair_feedback(refused_by, why)` as the next user turn, then run the same loop.
  - `converse` and `converse_blocking` keep their signatures and call these, so native code is untouched.
  - The calls made in a retry share the conversation's set of call ids, so they count toward the same `MAX_PROMPT_TOOL_CALLS`, and the turn after the limit is spent is `final_answer_only`, as on any turn.
- **`corvid-runtime/src/prompt_repair.rs`.** `prompt_repair_feedback`: the words a retry's text carries after the refused reply, from the same `RefusedBy::wording`, so both kinds of retry say one thing. `args_by_what_they_answer`: a turn's arguments with each feedback turn's words put as a fixed marker, so a record compares a retry turn by its conversation and refused reply, not by the words of the refusal.
- **`corvid-runtime/src/prompt_functions/journal.rs`.** The retry's turns are written under the conversation's own label. The first turn written after a retry begins carries `"retry_of": <refused reply>`; a saved answer followed by such a turn is no longer "the last turn", and a resumed conversation checks that the saved retry is the retry of the reply it holds. A job an earlier release saved holds its retry in the call journal: `earlier_retry` reads it there, through `DurableJobContext::recorded_model_call` (`runtime/job_journal.rs`, the call journal's own naming), only when the conversation was resumed and has no turns left.
- **`corvid-runtime/src/runtime/job_journal.rs`.** `retry_identity` also puts a function-calling retry turn's arguments as what they answer, so a held request's record names it that way.
- **`corvid-runtime/src/replay/mod.rs`.** `llm_args_match`: a model call's arguments match the recording's, or match by what they answer when both hold a feedback turn.
- **`corvid-runtime/src/llm/anthropic_tools.rs`.** A user turn in a function-calling history becomes a user message of one text block (it refused every role but assistant and tool before).
- **`corvid-vm/src/interp/prompt/tools.rs` and `cost.rs`.** `call_with_functions` keeps the conversation; `retry_with_functions` continues it. The repair loop uses it for a function-calling prompt and sends the old fresh call only for other prompts. `journal_names` is untouched (Mac's #346 change is in flight there).

## Decisions

- **The feedback is a user turn in the words of the retry's text,** not a new wording: one wording for both kinds of retry and both engines (#1329's `RefusedBy`).
- **The turn's text stays the prompt's.** The retry is a turn of the conversation, so it is sent and traced like every other turn; only its history grows.
- **The journal marks a retry by the reply it retries,** not by the refusal's words, so a release that rewords a refusal still serves the retry. The mark is on a turn's payload, not a checkpoint of its own, so a retry spends no extra job step.
- **An earlier release's job is read, not migrated.** Its retry is found under the name that release gave it; nothing is rewritten.
- **Alternatives weighed** are in the proposal's new section (`docs/proposals/function-calling-prompts-in-native-code.md`, "A repair retry continues the conversation").

## For the native half (Mac)

`prompt_exports.rs` keeps the conversation from attempt 0, with `converse_blocking_and_keep` in place of `converse_blocking`, and for each retry calls:

```rust
pub fn converse_blocking_again<F: RunsBlocking>(
    conversation: &mut Conversation<'_>,
    refused_reply: &serde_json::Value,
    refused_by: RefusedBy,
    feedback: &str,
    functions: &mut F,
    ask: impl FnMut(&Conversation<'_>) -> Result<LlmResponse, RuntimeError>,
) -> Result<LlmResponse, ConversationStop<F::Error>>
```

`Conversation<'r>` borrows the runtime, the `LlmRequest` and the model name for `'r`, so they must outlive the repair loop. Until native does this, a built program retries the old way, and a job whose conversation holds retry turns, resumed as a built binary, asks its retry again (no wrong answer; one repeated paid call).

## Found on the way

- The conversation's journal kept the job's next sequence from when it opened. Nothing else wrote a checkpoint during a conversation before; a retry comes after a judge's call, which the call journal records, so the retry's first turn was refused ("expected checkpoint 3, next sequence is 4"). `ConversationJournal::retry` now re-reads the job's next sequence and its remaining steps and calls. Held by the driver test below.

## Tests

- `crates/corvid-driver/tests/a_function_calling_prompts_retry_resumes_from_the_job_journal.rs` (rewritten; it held the old behaviour):
  - `a_function_calling_prompts_retry_reads_the_results_and_resumes_from_its_journal`: the judge refuses `draft`; the retry turn offers the functions, carries the prompt's own text, and answers with what `lookup` returned, which it can read only in the conversation. The journal holds three turns under one label, the last marked `retry_of: "draft"`, and no checkpoint holds the refusal's words. Resumed, no model call is made. Before the change the retry had no tool turn, so the scripted model's `expect` panics.
  - `a_job_an_earlier_release_saved_with_its_retry_outside_the_conversation_still_resumes`: a journal built as an earlier release saved it (the retry turn taken out, the retry as a call-journal entry under the name that release gave it) resumes with no model call.
- `crates/corvid-runtime/src/prompt_functions/retry_tests.rs`: the retry sees the function's result and runs nothing twice; a retry's call counts toward the same limit and the turn after the eighth may only answer; a retry that begins with the limit spent is sent `final_answer_only`, and a call asked for anyway is refused "function-call limit of 8 exceeded"; the blocking driver does the same.
- `prompt_repair::tests::a_feedback_turn_is_compared_by_what_it_answers`, `replay::tests::a_function_calling_retry_turn_matches_by_its_conversation_not_its_words`, `anthropic_tools::tests::a_retrys_turns_follow_the_results_in_alternating_roles`.

## Tested

In WSL:

- `cargo test -p corvid-runtime --lib`: `ok. 1094 passed; 0 failed; 2 ignored`.
- `cargo test -p corvid-vm --lib`: `ok. 349 passed; 0 failed; 1 ignored`.
- `cargo test -p corvid-driver --test a_function_calling_prompts_retry_resumes_from_the_job_journal`: `ok. 2 passed`; `--test batch_prompts`: `ok. 8 passed`; `--test prompt_results`: `ok. 2 passed`.
- `cargo test -p corvid-cli --test a_function_calling_prompt_runs_alike_on_both_engines`: `ok. 3 passed`. It uses no `with repair`, so it shows the unchanged first conversation still runs alike on both engines; it does not exercise a retry.

## Not tested

- Driver tests that build a binary fail on this machine at `build_or_get_cached_native`, before any of their assertions: `a_durable_function_calling_prompt_resumes_on_either_engine` (4), `a_retry_recorded_in_earlier_words_replays_as_a_built_program`, `a_changed_return_type_diverges_as_a_built_program`. The interpreter tests in the same files passed (1 and 1). CI runs them.
- No live provider: OpenAI and Anthropic were not sent a retry turn. The Anthropic translation is held by a unit test.
- The native half: a built program still retries the old way.
