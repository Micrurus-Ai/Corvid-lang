# A built program shows where an unusable reply came from

Found by three of the AI testers on nightly-2026-12-30-807e568: a Python function that returned the wrong type stopped `corvid run` with `error: unusable reply: ...` and the call's place, but stopped the built program with `corvid: unusable reply: ...` and no place. A Python exception already showed its place on both.

## The cause

A failed call stops through `outage::fail_error_at`, which shows the call's place (`outage::shown_at`). A call that answered with a value of the wrong type stopped in `typed_json::write_answer` through `outage::fail`, without the place, although each caller had it. So the weakness was not Python's: every tool, `std:db` call and JSON builder whose answer did not fit lost its place.

## What changed

`write_answer` takes the call's place, and its unusable-reply stop goes through `shown_at`, the one function that shows a stop at its call. Its four callers pass the place they already had.

## Tested

- `crates/corvid-cli/tests/a_python_call_runs_alike_on_both_engines.rs::an_answer_of_the_wrong_type_stops_both_engines_at_its_call_in_the_same_words`: `corvid run` and the built binary print the same lines. It failed without the change (the built binary printed the old line with no place) and passes with it.
- Every test that reads an unusable reply: the codegen parity outages, `reranker_imports`, `a_calc_checked_answer_is_refused_alike`, `native_prompt_json`, `local_embeddings`, `native_prompt_streams`, `a_refused_recorded_answer_names_its_line`, the whole `a_python_call_runs_alike_on_both_engines`; `corvid-runtime --lib`.

## Not tested

- The `std:db` and JSON builder paths: each passes the place it already had, but no test makes either answer with a value of the wrong type.
