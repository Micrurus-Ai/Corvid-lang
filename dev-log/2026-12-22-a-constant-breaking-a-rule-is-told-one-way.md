# A constant that breaks a rule is told one way

Readiness item 244 (#1171).

**What was wrong.** A value that breaks a rule is refused while compiling in two ways. Written as a literal, `Order("Ana", 5, 12.50, "", 3)`, the checker refuses it (E0402), with its own copy of the sentence: "`Order.note` must be len_between(1, 20), but this value is \"\"". Built by a constant call to a calc, `order("Ana", 5, 12.50, "", 3)`, the compiler runs the call on the interpreter and refuses it (E0269) with the sentence a run stops with, which says the rule's `else` words: "`Order.note`: Write a note of up to 20 letters (this value is \"\", which `len_between(1, 20)` refuses)". So the checker's copy dropped the author's words. The checker's refusal of a constant argument (E0406) had the same second copy and the same gap.

Found on the way: E0269 quotes the call it refuses on one line by joining its words, which also squeezed the spaces inside a string literal, so `order("   ", ...)` was quoted as `order(" ", ...)`, a different value from the one the sentence names.

**Decision.** Both checker errors are written by the writers a run stops with, `corvid_ast::rule_refusal` (E0402) and `corvid_ast::argument_refusal` (E0406). The error kinds carry the rule's `else` words, taken from the rule. E0269 is unchanged apart from its quote: it still says "`<call>` can never succeed: " and then the run's sentence, because a constant call can fail many ways and the call is where to look. So the sentence after that prefix is, word for word, the sentence E0402 or E0406 says for the same value.

Considered: writing both in the servers' plain style ("Write text of 1 to 10 characters."). That changes the sentence a run stops with too, on the interpreter and in native code, since `rule_refusal` is that sentence's one writer; doing it only for the compile errors would make a third way to say a rule. It is filed as readiness item 291, to be done for all three at once. Error codes keep their meaning; only the words of a rule with `else` change.

**What changed.**

- `TypeErrorKind::RefinementOutOfRange` and `ArgumentOutOfRange` gain `message`, and their sentences come from `rule_refusal` and `argument_refusal`.
- `constant_calls::on_one_line` makes runs of spaces one space outside string literals and keeps each literal as written.

**Tested.**

- `crates/corvid-driver/tests/a_constant_breaking_a_rule_is_told_one_way.rs`: seven values on a record (text with `not_blank`, an `Int` range, a `Decimal` range with `at_most_places`, two rules with `else` words) and two parameters (with words and without), each compiled as a literal and as a constant call; requires the code and the whole message of each. It failed before the fix: first on the squeezed quote, then, with the quote fixed and the checker change taken out, on the rule with words.
- The unit test `a_quoted_expression_keeps_its_string_literals_as_written`.
- `corvid-types` lib (648, one updated: `a_built_in_rule_on_an_optional_field_holds_the_value_it_holds` held the old E0402 words for `Contact.age`, a rule with `else` words), `corvid-ast` lib (28), `corvid-driver` lib (297, with the error reference regenerated and checked), and the driver tests `calcs_at_compile_time` (5), `calc_refinements` (8), `refinements_hold` (6), `the_browser_checker_agrees` (3), `alias_refinements` (4); `cargo check --workspace --tests`. All on Linux (WSL).

**Not tested.** Native code: nothing it runs changed, and no test that builds a binary was run here. The rest of the driver's and the CLI's integration tests run in CI. A calc rule broken by a literal is not checked by the checker; E0269 tells it.
