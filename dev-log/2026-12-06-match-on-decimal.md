### A `match` on money

**Why.** The roadmap listed "a native `match` on literals of the text-held types (`Decimal`, durations)" as refused by a built binary. A pricing rule written as a `match` is ordinary backend code.

**What it turned out to be.** Running the fixture on both tiers showed the gap was not native. Neither tier could run such a `match`:

- A **decimal** literal in a pattern was typed `Float` by the checker and refused against a `Decimal` subject ("expected Decimal, got Float"). A number literal assigned to a `Decimal` has always been read as a decimal; a pattern was the one place it was not, though the AST's own comment anticipates "`-19.99` in a pattern".
- A **duration** literal is not a pattern the grammar accepts: `90 seconds -> ...` is a parse error.

**What was built, for decimals.**

- **Checker:** a number literal matched against a `Decimal` is read as a decimal from its digits, exact, with the error a decimal literal that has no exact value already gets.
- **Lowering:** the pattern reaches both tiers as a decimal literal, read by the parser the checker used.
- **Native:** the arm compares through `corvid_decimal_compare`, the comparison `==` makes between two decimals.

**Decision: compare by value, never the text.** Natively a decimal is held as its canonical text, and a text comparison was one existing call away. It would be wrong: `2.5` and `2.50` are one amount, and the interpreter compares values.

**Durations: filed, not built.** A duration literal as a pattern is new shared grammar, so it is on the roadmap to be proposed to frontend development first. I had written a native duration arm and fixture cases before running the parser on the syntax; both were removed, so no arm ships that no program can reach.

**Three tiers.** Backend: money rules written as a `match` work, on both tiers. AI and frontend: nothing new; no grammar changed, since a number literal was already a pattern.

**Proof.** The parity fixture `literal_match.cor` on both tiers: a decimal matched however it was written or computed (`1.25 + 1.25` against `2.5`), a negative one, and a decimal literal inside `Some(...)`, with the harness's leak count. The checker, IR, interpreter and code generator suites (980 tests) pass.
