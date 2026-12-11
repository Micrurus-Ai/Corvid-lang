### The launch check counts excerpts

**Why.** The snippet test gained a third kind of compiled block the same day: `corvid in NAME`, an excerpt compiled after its page's hidden context. The launch check's gate "every page with examples is in the test that compiles them" recognised a compiled block by its opening line and did not know this one, so a page whose only examples were excerpts would have been invisible to it.

**What changed.** The gate's pattern matches `corvid in NAME` too. A `corvid-fragment` is still not counted: it makes no claim to compile.

**Proof.** The gate's unit test has a page with one block of each of the three kinds and expects all three counted. With the old pattern it counts two and fails.

**Not tested here.** The test was not run against the old pattern.
