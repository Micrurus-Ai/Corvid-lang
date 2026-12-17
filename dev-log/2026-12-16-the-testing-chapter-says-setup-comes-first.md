### The testing chapter says a test's setup comes before its first assert

**Why.** Two AI testers on 0.2.4 wrote a line of setup between two assertions and learned the rule from the compiler. The compiler's message is good: it says what is wrong and both ways out. But the testing chapter was silent, and "setup between assertions is not supported yet" was on no list of what is not built (readiness item 170).

**What this change does.** The testing chapter says the rule, shows a test that is refused, quotes the compiler's message and gives the two things to do. [What works today](../docs/reference/what-works-today.md) lists setup between assertions as not built.

**Found on the way.** No test held that message. A new one does, with both declarations it applies to and both ways out compiling, so the chapter and the compiler cannot drift apart.

**Tested.** Four new tests in `crates/corvid-syntax/tests/setup_comes_before_the_first_assert.rs` pass. On Linux.

**Not tested.** The book's own check that its code samples are marked correctly (it runs in CI; the new sample is marked as a fragment because it is refused on purpose).

**Both tiers.** A page of the book, and what the compiler says about source.
