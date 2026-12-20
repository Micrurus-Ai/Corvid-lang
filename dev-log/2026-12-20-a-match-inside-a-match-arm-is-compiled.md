# A `match` inside a `match` arm is compiled

Readiness item 115. `"small" if n < 10 else "medium" if n < 100 else "large"` ran on the interpreter only: `corvid run` fell back to it and `corvid build` refused the program. A chained `if ... else` is a `match` on a `Bool` in another `match`'s arm, and native code lowered an arm's body only from a list of expressions (`result_match::operand_supported`) that had no `match` in it.

**The change.** A `match` in an arm is supported when native code runs that `match` itself: its subject is supported in an arm, and `supports_match` accepts its subject's type and its arms. It is lowered by the same `lower_match` as any other, which releases its own subject before it gives its value, so nothing it makes outlives the arm. That is the condition every expression on the list keeps.

**Tested.**

- `crates/corvid-codegen-cl/tests/parity/nested_match.rs`: a chained `if ... else` at and between each bound, and a `match` written in an arm on a value the outer arm bound, with a text made in the inner arm. Both compare the two engines under the leak detector. The chain was refused ("this match requires the interpreter") before the change.
- The whole parity suite (404) and `native_ability`'s tests (60).
- By hand: `corvid run` runs the chain natively with no fallback note, and `corvid build` builds it.

**Not tested.** A `match` in an arm's guard. It is accepted by the same rule, but no test writes one.
