### A failed comparison in a test shows both sides (market readiness, item 14)

**The gap.** `assert total(2, 2) == 5` failed with "assertion evaluated to false" and nothing else. Finding out what the left side was meant adding a print and running again. Item 7 showed the cost: a refused file call answered a clear error, and the test report hid it.

**Fix.** `eval_bool_assertion` in `crates/corvid-vm/src/interp/test_runner.rs`: when the asserted expression is a comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`), its two sides are evaluated once each, compared by the operator's own function (`eval_binop`, the one the interpreter uses), and kept. A failure prints them under the assertion with the REPL's value rendering:

```
FAIL numbers_differ
  Failed: assert <expr> - assertion evaluated to false
      left:  4
      right: 5
```

Each side is still evaluated exactly once, so a call in an assertion is not repeated to build the message. An assertion that is not a comparison (`assert ready`, `assert a == b and c`) is unchanged.

**Proof.** `crates/corvid-cli/tests/failed_asserts_show_values.rs`: numbers, text, records, an ordering and an `Err` against an `Ok` each show both sides; passing comparisons and a non-comparison show none. Interpreter and driver unit tests (579).

**Not checked.** The test was not run against the old runner: it asserts on the `left:` and `right:` lines, which the old fixed message cannot contain. The statistical form (`assert ... with confidence P over N runs`) reports its pass rate as before and shows no sides. The assertion's label is still `assert <expr>` and not the source text: filed below.

**Found and filed.** The report prints `assert <expr>` for every value assertion, so a test with several does not say which one failed; it should print the assertion's source text. Added to item 14's line on the list as the remaining half.
