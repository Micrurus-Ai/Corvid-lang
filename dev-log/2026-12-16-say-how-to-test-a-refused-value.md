### Say how to test a refused value

**Why.** A tester wrote `NewLoan("   ", "Tom", 3)` in a test, to hold that a blank value is refused, and got a compile error: the constant breaks the field's rule (readiness item 161). The error is right, and its help ("use a value the refinement admits") did not say how a refusal is tested.

**What changed.** When the refused constant is written in a `test`, the help says: a value its type refuses cannot be written, in a test or anywhere else; to test that a value is refused, read it as the program would receive it, `made = NewLoan.from_json("...")`, which gives a `Result`, and `assert made.is_err()` holds the refusal. Outside a test the help is unchanged. The error and its code (E0402) are unchanged.

**Tested.** `refinements_hold` and `alias_refinements` in the driver's tests, with a new test: the help in a test names `from_json` and `is_err()`, and the help in an agent does not. That a test written the way the help says passes was run by hand with `corvid test` (2 passed). On Linux.

**Not tested.** The new test was written with the change; the old help is quoted above. The rest of the workspace's tests run in CI.

**Left as it is.** A constant refused by a calc of one's own is reported by a different check and keeps its own help; a value held by such a rule cannot come from `from_json` yet, so the same advice would be wrong there.

**Both tiers.** A compiler message, the same for a program run or built.
