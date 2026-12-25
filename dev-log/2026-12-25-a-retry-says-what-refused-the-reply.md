# A retry says what refused the reply

Market-readiness item 435, found with #1325 (item 425).

## What was wrong

A `with repair N` retry's text is written by `prompt_repair_rendered` (`crates/corvid-runtime/src/prompt_repair.rs`), and it always said "It failed schema validation:" and "Respond again, matching the required schema exactly." A reply can also be refused by a `with judged` guard: the answer decoded, and the judge scored it below its floor. The retry then told the model its answer failed schema validation, which did not happen, and asked it to match a schema it already matched.

## What changed

- `corvid-runtime`: `RefusedBy` (`Type` or `Judge`) names what refused the reply. `prompt_repair_rendered(rendered, reply, refused_by, why)` takes it. The type's words are unchanged. The judge's are "A judge refused it: {why}" and "Respond again, with an answer the judge will accept."
- `RepairRetry::read` tries every kind's words, so it reads the text every release has written (the type's words, for every refusal) and the new judge's words. The kind is read back but nothing matches on it: replay, recorded answers and the job journal still match a retry by the prompt's text and the refused reply. An earlier release's judged retry, written in the type's words, therefore matches today's.
- Interpreter (`corvid-vm/src/interp/prompt/cost.rs`): the repair loop already decoded and then judged in two steps; each step's refusal is now tagged with its kind, and the retry is written with it.
- Native (`ffi_bridge/prompt_exports.rs`): `corvid_prompt_call_typed` already had the two refusals in two places, the judge's branch and the decode's branch. Each now passes its kind. No logic changed, and codegen did not change. Judged guards do run in built programs: `a_judges_guard_asks_the_same_questions_on_both_tiers` in `native_prompt_json.rs` builds one and checks both tiers send the same texts.

## Decisions

- **The kind is passed, not read from the reason's words.** Reading "judged guard failed" out of the reason would parse prose that changes by design.
- **The type's words stay.** They are what every release has written, so traces and journals of decode retries keep matching exactly, and they are true for every refusal of that kind. Rewording them would change what every repaired prompt sends for no gain in truth.
- **Only two kinds.** No other refusal reaches the repair loop on either engine: on the interpreter only `UnusableReply` from decoding or the judge is retried, and in a built program only those two branches write a retry.

## Tested

On Linux (WSL):

- `cargo test -p corvid-runtime --lib -- prompt_repair replay::tests recorded:: job_journal a_job_resumed held_record`: 29 passed, 2 new. `a_judged_refusal_is_told_as_the_judges` checks the judge's words in full and that they read back. `a_judged_retry_in_the_words_earlier_releases_wrote_still_matches` holds an earlier release's judged retry as a literal and checks it matches today's, and `reads_the_retry_text_releases_have_written` still holds the decode literal.
- `cargo test -p corvid-vm --lib -- judged a_reply_its_type repair`: 7 passed, 2 new. `a_judged_refusal_is_retried_saying_the_judge_refused_it` checks the retry says the judge refused it and never mentions a schema, and that a trace rewritten to the earlier words replays to the same failure with no divergence. `a_reply_its_type_refuses_is_retried_saying_it_failed_schema_validation` checks a decode refusal's retry keeps its words.
- With the runtime and interpreter changes taken out and the new tests kept, the judged test failed and the decode test passed, as it should: its words did not change.
- `cargo check` of `corvid-driver`'s `native_prompt_json` and `a_repair_retry_replays_by_what_it_answers`, and `corvid-cli`'s `native_route_recorded_answers`: they compile.

## Not tested

- `native_prompt_json.rs`'s judged test, now also asserting the judge's words, was not run here (native builds are not run in this worktree); CI runs it.
- The full suites, parity and `verify --corpus`: left to CI.
