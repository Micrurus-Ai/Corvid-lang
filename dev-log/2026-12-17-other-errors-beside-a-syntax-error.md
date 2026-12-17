# Other errors are shown beside a syntax error

2026-12-17. Market readiness item 193, filed with 177.

## What was done

Since 177, a file with a syntax error was told about its syntax errors only. A declaration that does not parse is left out of the program, so its uses come back as undefined names and wrong argument counts that are not real mistakes. The fix then dropped every other error too, and an unrelated mistake surfaced only after the syntax was fixed, one round at a time.

Now only what follows from a broken declaration is dropped. An error is dropped when it lies in the text of a top-level declaration that holds a syntax error, or when it names what that declaration declares (`` `rename` ``, `` `Loan.add` ``). Every other error is shown beside the syntax error.

A declaration's text runs from its first unindented line, with any `@` lines above it, to the next unindented line. Its name is the word after its keyword. This works from the source text and the syntax errors' places, so it needs nothing from how the parser recovers.

## Tested

- `syntax_errors_stand_alone::an_unrelated_mistake_is_shown_beside_a_syntax_error` (new): an action with no `requires` plus an unrelated undefined name in another agent gives both, `E0056` and `E0301`. The call to the broken action stays out.
- The four tests from 177 still pass, so the consequences are still dropped. The driver's 287 unit tests passed; `cargo check --workspace --tests` is clean.
- Not tested: a consequence whose message names neither the broken declaration nor lies in it, such as a type mismatch caused by a type that did not parse. It would now be shown.
