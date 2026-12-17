### A match that leaves a case out is told which case

**Why.** An AI tester on 0.2.4 removed the `Some(Other)` arm from a match on an `Option<Kind>` and was told `missing `Some(_)``. The match had three `Some(...)` arms. The message named the constructor, not the case (readiness item 183, its second half; issue #745).

**What this change does.** The missing case is written as an arm would write it, at any depth: `Some(Other)`, `Ok(Other)`, `false`. Every case left out is named: `Meals` and `Other`. A variant with a payload is written with it, `Denied(_)`. A type with unboundedly many values (a number, text) has no last case to name and keeps "missing a catch-all arm".

**One walk, not two.** Whether a match is complete was decided by a walk over the arms, and what was missing was then worked out again by separate code for each type, which is how the two came to disagree. The walk now returns the combination nothing matched, and "is it complete" is "did it return none". What is reported missing is exactly what made the match incomplete.

**Tested.** Six new tests in `crates/corvid-driver/tests/a_missing_match_arm_is_named.rs`: one case of a payload, several cases (an `Option`, a choice, a `Bool`), a case inside a `Result`, a number, and a whole match. The type checker's own tests pass unchanged (616), and the book's snippets compile. On Linux.

**Not tested.** A record pattern's missing case by a test of its own (the code writes it as `{ field: case, .. }`). `corvid check` by hand.

**Changed for a reader.** `missing variant(s) `Denied`` is now `missing `Denied(_)``; the pattern-matching chapter shows the new line. `E0401` keeps its code and meaning.

**Both tiers.** What the compiler says about source, before any program runs.
