### Every claim on the front page names its test

**Why.** The launch check's sixth gate was named and not built. The README says it shows only what runs today, and nothing held it to that.

**What changed.**
- `docs/launch/front-page-claims.md` lists each sentence under "Why developers choose Corvid" and each row of the comparison table with the test that shows it: 26 claims, 25 with tests, one marked as rhetoric.
- The launch check reads the claims out of the README and fails for a claim with no row, a row the README no longer says, or a row naming a test that does not exist.
- Two tests were written because the claim had none:
  - `a_renamed_field_is_reported_in_every_layer`: one table column is read by a model call, a view, a database query and a route; renaming it in its declaration is refused at each of the four, by line.
  - `generate_sdk_command`: `corvid generate sdk` run once per language writes code carrying the program's type. No test ran that command before.

**What it found.** Four sentences said more than the tests show, and the README is corrected:
- *Budgets.* "The compiler calculates the worst-case AI spend of every function" and "code that could break it does not compile". A bound is proven only where each call has a price and a token limit; otherwise the program compiles and the budget is held as it runs. The README now says both.
- *SDKs.* "Python, Swift and Kotlin SDKs" are typed models; only TypeScript gets a client. "They cannot drift from the server" is now what is true: a change that breaks a caller is listed.
- *Errors.* "Suggests the exact fix" held for some errors, not all. Now: where it knows the fix, it gives the line to paste.
- *Approval.* "An irreversible operation needs an explicit approve". The requirement follows from `dangerous` or a trust level, not from `reversible: false`. Now: an operation you mark `dangerous`.

**Decisions.**
- *Correct the sentence now, file the stronger feature.* The front page must be true today. Making each original sentence true (a budget that refuses an unprovable bound, full clients for three more languages, a fix on every error, approval required by `reversible: false`) is filed on the list.
- *A new page, not the old claim audit.* `docs/meta/launch-claim-audit.md` was written for the earlier front page and is read by `corvid claim audit`; it is left as it is.
- *The claims are read from the README,* so a new sentence fails the check until it has a row.
- *A row names a test function,* not a file or a command, so a renamed or deleted test fails the check.

**Tested.** The gate's own tests: a claim with no row, a stale row, a missing test, a missing file, an unexplained rhetoric mark, and a front page with no claims each fail; a complete inventory passes. The two new Rust tests pass. The gate passes on the README as corrected.

**Not tested.** Whether each named test proves its sentence: the check cannot tell, and the page says so. I read the tests a search reported and wrote the rows from that; the page lists what they do not show. The Swift and Kotlin models are compiled only in CI.
