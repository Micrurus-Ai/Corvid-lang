# Recorded answers match a repair retry by what it answers

Readiness item 421, found with 409 (#1319), which this is stacked on.

**What was weak.** #1319 made replay match a `with repair N` retry by the prompt's text and the refused reply, not by the words that say why the reply was refused (#1311 changed those words). Two other records still matched a retry by its exact text:

- Recorded answers (`crates/corvid-runtime/src/llm/recorded.rs`) look an answer up by the call's text. An answer recorded for a retry before #1311 was not found, so the call was refused by name.
- A durable job's journal and a held request's record (`runtime/job_journal.rs`, `held_record.rs`) name a call by a SHA-256 fingerprint of its identity, which held the retry's whole text. A job resumed by a release that words a refusal differently asked the model again at that retry: it cost money, and the model could answer differently.

**What it does now.** The rule lives once, in `prompt_repair.rs`, next to the writer and reader of the retry text:

- `RepairRetry::ask_the_same(recorded, live, same_text, same_reply)`: the same text, or, when both texts are retries, the same prompt text and the same refused reply. Replay calls it with its own comparisons (line endings, retrieval times). Recorded answers call it with exact comparisons, and only when the call's text is a retry and has no exact match. Of several matching answers the file's last line wins, as it already did for the same question written twice.
- `RepairRetry::answers(text)`: the same rule as a value that can be hashed (`{prompt, refused_reply}`), for the records that fingerprint a call. `call_label` (the one naming function the job journal and a held request's record share) names a model call whose text is a retry by its identity with the text replaced by `{"repair_retry": answers}`. An object never equals a string, so a retry's name cannot collide with a plain prompt's.

Every other call is named, and every other question matched, exactly as before; a unit test holds the name of a plain model call and of a tool call against the formula every earlier release used.

**Decided here.**

- A retry also carries `earlier`, the name earlier releases gave it from its exact text, and a lookup reads it when the new name has no entry. So a journal or held record written by an earlier release still resumes where the retry's words are unchanged, as it did before. A new entry is written under the new name only.
- A job started before #1311 and resumed after it, at a retry, still asks the model again. Its journal holds only a fingerprint of the retry's whole text in the old words, which cannot be read back, and regenerating the old words would mean keeping the old wording code alive. Said in the release note and the learnings entry. Jobs started from this release on resume across any later rewording.
- Recorded answers search only on a miss for a retry, so a plain question costs one map lookup, as before.

**Native code.** No change to `ffi_bridge` or codegen. A built program's prompt calls `call_llm_structured`, which goes through the runtime's `call_llm_cacheable` and the same `journal_lookup` and adapter registry (`RecordedAnswers` is an adapter there). `native_route_recorded_answers` now also builds a server whose prompt is repaired once, with the retry's answer recorded in the earlier words, and checks that `corvid serve` and the built server both answer it.

**Also changed.** The release note from #1311 (`docs/releases/next-a-model-is-told-a-broken-rule-in-the-same-words.md`) and #1319's learnings entry said recorded answers and job journals still matched by exact text. Both now say what holds.

**Found on the way** (in the PR body for the readiness list):

- A function-calling prompt journals its own turns (`corvid-vm/src/interp/prompt/journal.rs`), not through `call_label`. Not checked whether a retry can reach it; if it can, it fingerprints the retry's whole text too.

## Tested

On Linux (WSL), with the fix:

- `cargo test -p corvid-runtime --lib -- prompt_repair replay::tests recorded:: job_journal a_job_resumed held_record`: 27 passed. New: `prompt_repair::tests::a_retry_is_the_same_question_whatever_its_refusal_says`; `recorded::tests::an_answer_recorded_for_a_retry_answers_it_after_its_refusal_is_reworded` (an answer keyed by a retry in the words before #1311 answers today's retry; another prompt text, another refused reply and a changed plain prompt are still refused by name; a plain prompt is still answered by its text); `job_journal::tests::a_retry_is_named_by_what_it_answers_and_every_other_call_as_before` (a plain model call and a tool call keep the name earlier releases gave them; a retry worded two ways gets one name, and carries its old name as `earlier`); `llm_tests::a_job_resumed_across_a_reworded_refusal_is_served_its_retry` (a job asked once in one wording and resumed in another is served, with no new model call; another refused reply is asked; a journal entry written under the old exact-text name is still served).

With the new matching turned off (the recorded-answers search skipped, and every call named from its exact text, as before), the three new tests in recorded answers, the job journal and the resumed job failed; the other 9 run with them passed.

- `cargo test -p corvid-cli --test native_route_recorded_answers --no-run`: compiled. It was not run here: it builds a native server, and native builds are left to CI on this machine.

## Not tested

- `native_route_recorded_answers` run end to end (the built server and `corvid serve` answering a retry recorded in earlier words): left to CI.
- The full corvid-runtime, corvid-cli and corvid-driver suites, parity and `verify --corpus`: left to CI.
- A journal or answers file written by a published release's binary.
- Windows and macOS.
