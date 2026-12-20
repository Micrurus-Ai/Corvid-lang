# Text joined to grounded text in a match arm builds natively

Found while building [a built program catches a failed citation check](2026-12-20-a-built-program-catches-a-failed-citation-check.md): the proposal's own program, which matches on the `Result` a `try` gives and writes `Ok(reply) -> "answer: " + reply`, did not build. `corvid build` refused the `match` as one "that requires the interpreter".

## What changed

`result_match::operand_supported`, the one list of what a `match` arm may hold in native code, now admits `+` on text and grounded text (`requires_grounded_string_concat`). The same `+` already built in a statement. Its lowering takes each operand, joins them through the runtime and releases each operand it owns before it gives the joined value. So nothing it makes outlives the arm, the rule the list holds every operand to.

## Tested

- `parity/tool.rs::text_joined_to_grounded_text_in_a_match_arm_matches_the_interpreter`: an arm joining text on both sides of a grounded reply, and a plain `Err` arm, on both engines with the leak count. Without the change it fails with the refusal.
- `parity/citations.rs::a_match_on_the_result_says_the_reason_or_the_cited_answer_on_both_engines`: the proposal's program, an uncited answer giving the reason and a cited one giving the answer, on both engines with the leak count.
- The whole parity suite (408), `corvid-codegen-cl` lib (72) and `native_ability` (60).

## Not tested

- An arm that joins grounded text to the answer of a call, not a name or a literal. It is admitted by the same rule, which recurses into each operand, but no test writes one.
