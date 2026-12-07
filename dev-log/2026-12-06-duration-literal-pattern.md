### A duration literal is a pattern, as the grammar always said

**The defect.** `90 seconds -> ...` in a `match` was a parse error on both tiers: the pattern parser read the number and then refused the unit word. A `match` on a `Duration` could only bind or use `_`.

**How it was found, and nearly mishandled.** The roadmap listed "native `match` on `Decimal` and duration literals" as a native gap. Running the fixture showed it failed in the parser. I filed it as new shared grammar and began a proposal for frontend development. Before sending it I read the grammar reference: `literal_pattern ::= literal`, and `literal` includes `duration_literal`. The reference has always allowed it. The surface disagreed with the spec, so the surface is what gets fixed, and no proposal is needed for a form the shared grammar already has. The draft proposal was deleted unsent.

**What was built.**

- **Parser:** a number in a pattern followed by a unit word is a duration literal, read exactly as an expression reads it.
- **Checker:** the literal is held to the rules it has in an expression: a calendar unit, or a value with no exact duration, is the same error.
- **Lowering and the interpreter** already carried a duration literal pattern; a comment there said the parser never produced one.
- **Native:** the arm compares through the runtime's duration comparison, as `==` does, beside the decimal arm from #306.

**Decision: by value.** `90 seconds` matches a minute and a half on both tiers. Natively a duration is its canonical text; comparing text would be wrong for the same reason it is for a decimal.

**Three tiers.** Backend: timeout and retry rules can be written as a `match`. Frontend: the page language shares this grammar, and the form was already in the reference both sides parse from; nothing a page writes today changes meaning, since the form was a parse error. AI: nothing new.

**Proof.** The parity fixture `literal_match.cor` on both tiers: a duration matched across units (`1 minutes + 30 seconds` against `90 seconds`), and one inside `Some(...)` written in another unit (`1.5 hours` against `90 minutes`). The parser, checker, IR and interpreter suites (1214 tests) pass, the grammar drift test among them.
