# An ensemble answers a stream of typed items

2026-12-17. Issue #856, found by Mac while widening native streams.

## What was wrong

The vote, the adversarial check and confidence escalation each turned a member's whole answer into the text they compare and record with `model_json(value, &prompt.return_ty)`. That reads a `Stream<Step>` as one `Step`. A typed stream's whole answer is the list of items, so the vote failed with "the value is List where its type says Step". Their test overrides decoded the same way, with `from_model_json(val, &prompt.return_ty)`.

## What was done

Two helpers in `interp/prompt/mod.rs`, beside `answer_type`:
- `answer_model_json` writes a whole answer by `answer_type`, which is `List<Step>` for a typed stream.
- `whole_answer_value` reads one through `corvid_prompt_format::whole_answer_json`.

All eight places that handle a whole answer use them: voting, adversarial, escalation, and both override paths in `cost.rs`, which already read overrides correctly but by a copy of the rule. Per-chunk `model_json` in `route_dispatch.rs` still reads one item, which is right there.

## Native code

A built program refuses a typed stream with an ensemble by name. Mac widens native code next, through the bridge's own whole-answer decoding. Mac's test in #857 asserts the interpreter fails. Whichever of #857 and this lands second flips that half to the interpreter's answer, as agreed.

## Tested

- `tests::dispatch::a_streamed_ensemble_of_typed_items_votes_on_whole_answers` (new): three members, two agreeing; the loop reads "pack, go".
- With the fix set aside and the test kept, it fails; with the fix, it passes.
- `cargo nextest run -p corvid-vm --lib`: 324 passed.

## Not tested

- The adversarial and escalation paths with a typed stream have no test of their own; they share the corrected helpers.
- Native code, which refuses this case by name today.

**Review fix.** The step event after a vote and after an adversarial check recorded the answer as a bare list, while a replay or fork feeds the recorded answer back through the reader that wants `{"items": [...]}`. Both now record it through `recorded_answer_json`, which writes it with the shared `corvid_prompt_format::into_whole_answer_json`. The ensemble test now records a run and replays it against models that answer differently; it failed before the fix.
