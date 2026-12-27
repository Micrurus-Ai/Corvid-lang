# A recorded answer its prompt's type refuses names its line

2026-12-27. Readiness 687, the runtime and interpreter half. Runs on the interpreter; native is open. **Nothing here has been compiled or run yet** (see "Not tested").

## What was wrong

With `[models] answers = "recorded"`, a line of an answers file that is not a value of its prompt's return type, such as `"answer": "Vehicle"` for a choice of `Low`, `Normal` and `Urgent`, was dropped without a word inside `try ... else`: the fallback answered and nothing was printed, on both engines. A question nobody recorded, in the same place, prints a notice with the line to add. Without the `try`, the run stopped with the type's reason and no file or line. The mistake is in the developer's own file, and nothing pointed at it.

## What changed

- **The answer says where it was read.** `LlmResponse` has `recorded_from: Option<RecordedSource>`, the answers file and the line, counted from 1. The recorded-answers adapter sets it; every other adapter leaves it `None`, and so does the model a project names for unrecorded questions. It travels with the reply, so the place that refuses the reply does not look the question up a second time, which could find a file that changed in between.
- **One sentence.** `corvid_runtime::llm::recorded::unusable_recorded_answer(prompt, reason, file, line)`, beside `missing_answer` and `fallback_notice`: ``prompt `triage` has a recorded answer its type does not accept (expected one of Low, Normal, Urgent, found "Vehicle"); correct line 4 of `answers/triage.jsonl` ``. `RecordedSource::refused(prompt, reason)` calls it.
- **The interpreter says it.** When a reply's type refuses it and the reply carries `recorded_from`, the stop's message is that sentence, and the error carries it as `said_by_fallback`. A `try ... else` that answers in its place prints it through the notice a missing answer uses, so `corvid test` treats it by the same rule. A prompt answered by several models (`ensemble`) is covered too.

`LlmResponse::new` is now the one place a response's fields get their empty values, and the other constructors start from it, so the next field does not touch every caller. No file in the repository builds an `LlmResponse` field by field any more except through `..`.

## Decisions

- **Only a recorded answer is told.** A live model's unusable reply caught by `try ... else` is the program handling a model's mistake as written. A test's stand-in model is not a recorded answer either.
- **The retry is told the type's own reason.** `with repair N` sends the refused reply and the reason back. That text is part of what a retry's recorded answer is matched by, and native code writes it the same way, so the new sentence is made only once the retries are spent.
- **A field on the error, not a new kind of error.** `InterpError::said_by_fallback` mirrors what native code carries with a caught failure. A new error kind would have had to repeat every rule an unusable reply has (what `try` catches, what a retry repeats, what a row may be marked for).
- **A long reason is cut at 200 characters**, the length a refused value is shown back at everywhere else, followed by its length. The reason is the sentence an unusable reply is already told in, so it shows nothing that was not shown before.
- **The file is named from the folder the program was started in** when it is inside it. The answers folder is held as a full path.

## Also fixed (readiness 721)

For a prompt returning `Option<Priority>`, the missing-answer message said its placeholder was "empty text, zero, or the first of each choice" and named no option. It now names the options and says to write `null` for none. Its own commit.

## For the native half

In `crates/corvid-runtime/src/ffi_bridge/prompt_exports.rs`, at each of the three places that make `Caught::new(FailureKind::Unusable, ...)` for a reply its type refused: when the response that was refused has `recorded_from`, build `source.refused(prompt_name, reason)`, use it as the message after `unusable reply: `, and set the caught failure's `said_by_fallback` to `fallback_notice` of it. Then remove the `ignore` on `both_engines_name_the_line_of_a_refused_recorded_answer`.

## Tested

Nothing yet.

## Not tested

- **The whole change.** The build machine's disk was under the limit the session works to (5.2 GB free where 6 GB is the floor) with other builds running, so no `cargo` command was run: not a check, not a test. The code and tests were read through for mistakes, which is not the same thing.
- Written and waiting to run: three unit tests in `crates/corvid-runtime/src/llm/recorded.rs`, and `crates/corvid-cli/tests/a_refused_recorded_answer_names_its_line.rs` (the notice under `corvid run`, in `corvid serve`'s log, the stop without a `try`, `failure.message`, an accepted answer, a stand-in model's reply).
- The test of both engines in that file is ignored until the native half is built.

## Found on the way

- A recorded answer that a `with judged` guard refuses, and one for a prompt that returns a `Stream`, are still not named by line.
- An answer served from a durable job's journal no longer knows it was a recorded answer, so a refusal after a resume would not name the line.
