# A model is told a broken rule in the same words

Readiness item 313, found with #1219.

**What was wrong.** A value that breaks a field's built-in rule was told one way when a run or a built program stopped on it, and the compiler refused it ("`Person.age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)", from `corvid_ast::rule_refusal`), and other ways when it arrived as JSON. The item named `corvid_vm::conv::ConvError::RefinementViolated` ("field `age` on `Person` must be a number between 0 and 150, and 969 is not"). Reading the path showed the message a model actually reads on a `with repair N` retry is a different one: a prompt's reply and a tool's answer are read by the public decoder on both engines (`corvid_public_json::decode`, through `from_model_json` on the interpreter and `native_answer_from_model_reply` in a built program), so the retry said `JsonDecodeError::message`: "at `age`: expected a number between 0 and 150, found 969", or with `else` words "at `quantity`: Order between 1 and 99 (found 100)". `ConvError` is the interpreter's own JSON form, read for runtime handles, replays, approvals and a connector's error body. So one rule had four sentences, and the book quoted the one a model never read.

**Decision.** Both decoders say the one sentence.

- `JsonDecodeError::message`, for a refusal by a built-in rule, is written by `corvid_ast::calc_rule_refusal`, the writer `rule_refusal` itself uses, from what that function would give it: the rule as the source spells it (the refusal's `rule`) and what a person is told (`Why::rule_told`: the `else` words, or `rule_sentence`). The place is the value's path in the JSON, which is where a model finds it in its reply: "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)"; nested, "`lines[1].quantity`: ...". A value that is the whole of what was read names no place.
- `ConvError::RefinementViolated` holds the rule and what it measures (`Type::rule_measures`, as the run's stop asks), and says `rule_refusal` with `Type.field` as the place, the sentence a run stops with.

Considered: naming the place `Person.age` in the decoder's message too. The decoder's path locates the value in a nested reply (`people[2].age`), which `Person.age` does not, and the path is what every other decode refusal already names. Considered: keeping "found" for decoder refusals. That keeps a fourth wording; the point is one sentence.

Every other decode refusal (a wrong kind, a missing field) keeps its words. A rule of the program's own (a calc rule) keeps its own refusal. Calling `calc_rule_refusal` with an empty place now leaves the place out instead of writing two empty code marks.

Native code: nothing in the code generator changed. A built program reads a model's reply and a tool's answer with the same `corvid_public_json::decode` and `JsonDecodeError::message`, so the one change in `corvid-public-json` reaches both engines. No edit to Mac's `ffi_bridge` was needed.

**What changed.** `corvid-public-json`: `Why::rule_told`, `JsonDecodeError::message`, a unit test. `corvid-ast`: `calc_rule_refusal` with an empty place. `corvid-vm`: `ConvError::RefinementViolated` and its tests. Tests holding the old words: the decoder parity test (corvid-codegen-cl), `a_built_in_rule_says_the_authors_words` (corvid-driver). New both-tier test `a_reply_that_breaks_a_rule_is_told_the_one_sentence_on_both_tiers` (corvid-driver, `native_prompt_json`). The types chapter of the book.

**Tested.** See the pull request: which tests were seen failing on the old words, and which passed after.
