# A test shows the question nobody recorded, and is quiet when it checks the answer

## Why

Under `corvid test`, when a prompt has no recorded answer and a `try ... else` fallback answers, one line was printed: "prompt `classify` has no recorded answer, so its `try ... else` fallback answered". Testers met it wrong both ways (readiness item 226, and 154 and 220 before it).

- A passing test printed it when the assertion held a value a calc made from the fallback's answer. The first application's own test does exactly that: `assert kind_name(kind_of("something nobody recorded")) == "Not sorted yet"`, where `kind_of` returns `try Some(classify(name)) else None` and `kind_name` is a calc. Three rounds of testers saw a notice on a test the book tells them to write.
- A failing test printed the same line, without the question asked. The author could not write the recorded-answer line without guessing how a `Decimal` or an `Int` is written into the question. `corvid run` and `corvid serve` print the question and the line to paste.

## What changed

**The notice is the one `corvid run` prints.** `crates/corvid-vm/src/interp/test_fallbacks.rs`: a `Notice` holds the message the recorded answers gave (the question and the line to paste) and says it when its last copy goes. Outside a test nothing keeps a copy, so it is said as the fallback answers, as before; in a test it is said unless the test checks the answer. There is one place that writes the sentence, where there were two (`interp.rs` wrote the full one and `test_fallbacks.rs` the short one). An `eval` prints the full notice too.

**The answer is followed through what only computes.** `Fallbacks::answer` said which fallback an expression's value is: a local that holds it, the `try` itself, or a call that returned it unchanged. It now also follows:

- `Some(x)`, `Ok(x)`, `Err(x)`: the answer wrapped;
- `match x: ...`: a value chosen by the answer's shape;
- a call to a calc with the answer among its arguments (`eval_call` in `interp.rs`, `Fallbacks::computed_from`). A calc only computes, so its result is decided by its arguments.

The rule is kept narrow on purpose. An agent that is not a calc may ask a model, write a row or return something unrelated, so what it returns for the answer is not the answer, and the notice stays. A calculation written in the test (`answer + "!"`, `answer.length()`) stays too: following every operator and method was not needed for the book's shape and is left for when a tester needs it. A calc given two fallbacks' answers settles the first one's notice, and the second is said: saying more than needed is the safe side.

**The runtime's flag is renamed** from `with_brief_fallback_notices` to `with_fallback_notices_held_for_tests`: the notice is no longer brief, and the flag now only says that a `test` may settle it. A doc comment for `with_approver` that had ended up above the wrong function is back above its own.

## Alternatives

- Quiet whenever the test passes (the item's own first wording). Refused: a test that passes without looking at the fallback's answer would hide that a recording is missing, which is what the notice is for.
- Follow the answer through every expression (taint on the value). It would be the complete rule, and it needs a mark on values, not on expressions; this module follows expressions. Left as the wider form.

## Tested

Run in WSL on the shared target, with the changed files touched before each build.

- `crates/corvid-cli/tests/unrecorded_answer_falls_back.rs`, the tests of `corvid test`:
  - `checking_what_a_calc_makes_of_the_fallback_answer_is_quiet`: the first application's shape, and the answer through `Some(...)`, a `match` in an agent, and a calc given a local that holds it, print nothing.
  - `a_calc_does_not_hide_an_answer_it_was_not_given`: a calc called with something else, and an agent that is not a calc, still print the notice.
  - `a_failing_test_shows_the_question_and_the_line_to_paste`: a failing test, directly and through a calc, shows the question and the line; a `Decimal` and an `Int` are shown as they are asked (`"19.99"` and `3`).
  - `only_the_call_whose_answer_was_checked_is_quiet`, `two_missing_answers_compared_with_each_other_are_both_said`, `checking_a_different_value_does_not_hide_a_missing_recording` (with an `eval`): changed on purpose from the one line to the full notice. The helper used to assert that no line to paste is printed under `corvid test`; it now asserts the opposite where a notice is owed.
- The built `corvid test` run by hand on a two-test project: the quiet test printed nothing, and the failing one printed the notice the reference page now shows, word for word.

## Not tested

- The tests were not run with the change taken out. The first run with the change had 12 of 13 passing; the one failure was a mistake in the new test's own program (a line of setup after an `assert`), fixed; the rerun passed 11 of 11, leaving out the two tests of a named model, which had passed in the first run and take two minutes each. What the tests held before is in their old assertions, which this change rewrites.
- `cargo check --workspace --all-targets` and the rest of the suite were not run here; the pull request's checks run them. The renamed runtime method is used in `corvid-cli` and `corvid-vm` only, and both built.
- `corvid eval` and a fallback taken inside a parallel arm under `corvid test` were read, not run: both now print the full notice as the fallback answers.
