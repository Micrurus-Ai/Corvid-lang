# A broken rule is told in plain words

Readiness item 291 (#1219).

**What was wrong.** A value that breaks a built-in rule without `else` words was told the rule as code: "`Order.name` must be len_between(1, 10) and not_blank, but this value is \"   \"", where a run stops, where a built program stops, and in the compile errors E0402, E0406 and E0269. Both servers refuse the same text with "Write text of 1 to 10 characters that is not blank." So one rule was said two ways depending on where it was broken, and a first-time reader was told the rule's spelling, not what to write.

**Decision.** `corvid_ast::rule_refusal` and `argument_refusal` now take the rule itself and what it measures (`Measured`: a number, text's characters or a list's items), not its spelling and its words. They say `Refinement::told`: the author's `else` words when the rule has them, and otherwise the plain sentence a server says, followed by the value and the rule as the source spells it, the shape a rule with words already had: "`Order.name`: Write text of 1 to 10 characters that is not blank (this value is \"   \", which `len_between(1, 10) and not_blank` refuses)". A parameter's adds ", in this call to `page`" inside the bracket.

The plain sentence has one writer. The verb ("Write", or "Send" for a list) was chosen in `corvid_public_json::Why::message`; it moved to `corvid_ast::rule_sentence`, which `Why::message` now calls and adds its full stop to, and which `Refinement::told` calls without the full stop. What a rule measures on a slot comes from one place too, `corvid_types::Type::rule_measures` (through `Option`, `Tainted` and `Uncertain`), asked by the interpreter's stop and by native code, which bakes the sentence into the program when it is built. The checker knows the constant it refuses, so it measures text as characters and a number as a number.

Considered: keeping the error kinds' rule spelling and words, and adding the plain sentence as a third string. That carries a copy of the rule's words beside the rule; holding the rule itself means every reader gets its words and its spelling from the one value. A rule that does not measure the value (which the checker refuses) has no plain sentence and keeps the old spelling, so the writer never says an empty sentence.

**What changed.**

- `corvid-ast`: `rule_refusal(slot, rule, measured)`, `argument_refusal(param, rule, measured, callable)`, `rule_sentence`, `Refinement::told`.
- `corvid-public-json`: `Why::message` says `rule_sentence`.
- `corvid-types`: `Type::rule_measures`; `TypeErrorKind::RefinementOutOfRange` and `ArgumentOutOfRange` carry `rule` and `measured` in place of `refinement` and `message`; their reference text says the plain sentence (error reference regenerated).
- `corvid-vm`: `InterpErrorKind::RefinementViolated` and `ArgumentOutOfRange` the same.
- `corvid-codegen-cl`: native checks pass the rule and `rule_measures`.
- Tests that held the old words, the types chapter of the book, and comments in the C runtime.

**Tested.** `a_literal_and_a_constant_call_that_break_a_rule_say_one_sentence` (corvid-driver) was changed to the new words first and run: it failed on the old E0402 sentence, as expected. After the change, `cargo check --workspace --tests` passed on Linux (WSL).

**Not tested locally.** The build machine's disk fell under 5 GB free after the check, so no test was run after the change; CI runs them. That includes the new unit test `a_rule_without_words_is_told_in_plain_words` (corvid-ast), the new parity test `a_rule_without_words_is_told_in_plain_words_on_both_tiers` (interpreter and built binary), the updated driver, types, vm, runtime and parity tests, the error reference check (`docs/reference/errors.md` was edited by hand to the regenerated text; its drift test checks it) and `verify --corpus`.

**Found on the way.** The model-repair message for a decoded value (`corvid_vm::conv::ConvError::RefinementViolated`, "field `age` on `Person` must be a number between 0 and 150, and 969 is not") is a third shape for the same refusal; filed as readiness item 307.
