# One conversation loop for function-calling prompts

Readiness item 437, slice 1 of [function-calling prompts in native code](../docs/proposals/function-calling-prompts-in-native-code.md), whose proposal is in #1371. Desktop agreed that Mac makes this move in corvid-vm.

## What changed

The conversation a function-calling prompt runs moved out of the interpreter, with no change in behaviour.

- **`corvid_runtime::prompt_functions::converse`** holds every rule of the conversation, moved as it was from `corvid-vm/src/interp/prompt/tools.rs`:
  - the definitions and history sent each turn;
  - one id per call, never repeated;
  - the eight-call limit, and the turn that may only answer;
  - a turn's calls all read before any runs;
  - `with batch` turns;
  - the durable job's journal identity;
  - each refusal's words.
- **`ConversationJournal` moved** to `corvid-runtime/src/prompt_functions/journal.rs`, by `git mv`. #1325's comment is kept: a repair retry never reaches it, and a change that sends one there must name it through `RepairRetry::answers`.
- **`PromptFunctions`** is all an engine gives the loop:
  - the definitions;
  - the names a journal uses for the functions;
  - how to read one argument;
  - how to run a function to the text the model reads;
  - how to charge a turn that asked for calls.

  The interpreter's implementation keeps `from_model_json`, `apply_closure`, `to_model_text`, the capture-free rule for a durable job, and its own cost charging.
- **`MUST_RETURN_STRING`** is the refusal for a prompt that returns anything but `String`. Native code will refuse with the same constant.

The journal's identity is unchanged. Slice 3 changes it, reading old names and writing new ones.

## Room left for item 433

Item 433 makes a repair retry one more turn of the conversation, journalled by the prompt's own journal. It can be built inside `converse`: the loop already owns the journal and the turn history, so a retry turn is one more pass of the loop, named through `RepairRetry::answers`.

## Tests

- **New: `prompt_functions/tests.rs`,** run with a scripted model and a function that adds, with no engine. It holds:
  - a call's result is sent back and the model answers;
  - only a turn that asks for calls is charged in the loop;
  - a bad call runs none of its turn;
  - each refusal's words: unknown function, missing argument, invalid argument, wrong count, missing id, empty calls, the limit, and a repeated id across turns.
- **Ran and passed:**
  - `a_function_calling_prompts_retry_resumes_from_the_job_journal`, unchanged;
  - `batch_prompts`: 8;
  - corvid-driver lib: 306;
  - corvid-vm, every test;
  - corvid-runtime lib: 1061;
  - corvid-cli `jobs` (16), `offline_ai` (5) and `model_providers` (1);
  - `cargo check --workspace --all-targets`.
- **Not run:** the rest of the corvid-cli suite, which CI runs.
