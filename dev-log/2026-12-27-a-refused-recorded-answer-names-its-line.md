# A recorded answer its prompt's type refuses names its line

2026-12-27. Readiness 687, both halves: the runtime and interpreter half, then the native half on the same branch. Runs on the interpreter and in native code, held by one test that runs both.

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

## The native half

In `crates/corvid-runtime/src/ffi_bridge/prompt_exports.rs`, one function, `refused_reply(prompt, reason, recorded_from)`, makes the caught failure at each of the three places a reply's type refuses it: an ensemble's vote, the stronger model a `with stronger` falls back to, and the last of `with repair N`'s tries. With no `recorded_from` it makes the same failure as before. With one, the message after `unusable reply: ` is `RecordedSource::refused(...)`, the sentence the interpreter prints, and the failure carries `fallback_notice` of it, through a new `Caught::said_by_fallback(...)` in `outage.rs`, so a `try ... else` prints the notice by the path a missing answer's already takes. An ensemble's refusal now carries the refused reply's `recorded_from` with its reason. The retry loop keeps the source of the reply whose type refused it, and forgets it when a `with judged` guard refused the last try, since that sentence is not built yet. The ignore on `both_engines_name_the_line_of_a_refused_recorded_answer` is removed.

## Tested

On Linux (WSL), one run each, after `origin/main` at 881d646fd was merged in:

- `cargo check --workspace --tests`: finished, exit 0.
- `cargo test -p corvid-runtime --lib llm::`: 89 passed. It holds the four new unit tests in `recorded.rs`.
- `cargo test -p corvid-vm --lib prompt`: 22 passed; `--lib outages`: 9 passed.
- `cargo test -p corvid-cli --test a_refused_recorded_answer_names_its_line`: 6 passed, 1 ignored (the notice under `corvid run`, in `corvid serve`'s log, the stop without a `try`, `failure.message`, accepted answers, a stand-in model's reply).
- The existing tests of recorded answers and fallbacks: `unrecorded_answer_falls_back`, `recorded_answer_template`, `recorded_answers_for_grounded_prompts`, `serve_recorded_answers`, `test_recorded_answers`, `a_fallback_says_so_on_both_engines`: 27 passed across the six, none failed.
- **Before and after, by hand.** The test's program run with a `corvid` built before this change printed `Urgent; not triaged yet; Normal` and nothing else, and without the `try` stopped with ``unusable reply: prompt `triage`: expected one of Low, Normal, Urgent, found "Vehicle"``. With the change it prints the notice, and the stop names line 3 of `answers/triage.jsonl`. The examples in the reference are from that run.

## Tested, the native half

On macOS, one run each, on this branch at 6c9013315 with the native change:

- `cargo test -p corvid-cli --test a_refused_recorded_answer_names_its_line`: 7 passed, none ignored. The test of both engines gives the same answer, the same notice and the same stop on both.
- The tests of recorded answers and fallbacks in built programs and servers: `a_built_library_follows_its_answers_line` 1, `a_built_program_follows_its_answers_line` 1, `a_built_server_says_where_model_answers_come_from` 3, `a_fallback_says_so_on_both_engines` 2, `native_route_recorded_answers` 1, `recorded_answers_for_grounded_prompts` 2, `test_recorded_answers` 3, `the_opening_example_runs_as_recorded` 2, `unrecorded_answer_falls_back` 13: all passed.
- `cargo test -p corvid-codegen-cl` parity: 497 passed. `cargo test -p corvid-runtime --lib outage`: 10 passed; `--lib llm::`: 89 passed.

## Not tested

- The new tests were not run as a suite against the old binary; the before-and-after above was done by hand with the same program.
- That a request without a `try` fails with HTTP 500 under `corvid serve` for this case.
- The rest of the test suite, `scripts/both_engines.py`, Windows and macOS. CI runs them.

## Found on the way

- A recorded answer that a `with judged` guard refuses, and one for a prompt that returns a `Stream`, are still not named by line.
- An answer served from a durable job's journal no longer knows it was a recorded answer, so a refusal after a resume would not name the line.
