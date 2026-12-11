### The launch check, first gates

**Why.** Market readiness item 42, slice 2 of `docs/proposals/launch-check.md`. "Is everything we show true?" was answered by reading a list and remembering which CI jobs matter. On 2026-12-10 that found, by accident, a recipes page where nothing compiled and the book's longest chapter outside the test that compiles its examples.

**What it is.** `python scripts/launch_check.py`, run from the repository. It prints each gate with `ok` or `FAIL` and why, and exits non-zero unless every gate passes.

| Gate | Today |
|---|---|
| No open item under "Wrong results" in the list | ok |
| Every page with examples is in the test that compiles them | FAIL: 23 pages with 170 examples |
| Every example in the checked pages compiles | ok |
| Every tour topic plays to the end | ok |
| The README's first example runs with no credentials | FAIL: not built |
| Every claim on the front page has evidence | FAIL: not built |
| The playground loads its examples | FAIL: not built |

**What the second gate found.** The reference (`docs/reference/`, 22 pages, 167 examples) and `docs/migration/from-python.md` are compiled by no test. Checking each reference example with `corvid check` by hand, 91 of 168 do not compile on their own. (That hand check counted one block more than the gate's 167; the two match a block's opening line slightly differently.) Most will be excerpts that need the lines around them; nobody has sorted which are excerpts and which are wrong. That is the largest unverified claim in the documentation, and it is filed.

**Decisions.**
- *A gate that cannot pass yet fails, by name.* Three gates are not built; they print why and count as failing. `--skip-tests` leaves out the two gates that run cargo, and reports them as not passing: a gate that did not run is not a pass.
- *Which pages count.* The README, the book, the guides, the recipes, the reference and the migration guide: what a reader learns from. Proposals, the dev-log, learnings, internals and archives are design history and are not held to it.
- *The list is read, not copied.* The first gate reads the "Wrong results" section of the market-readiness list. If that heading is ever renamed, the gate fails and says nothing was checked, so it cannot pass by finding nothing.
- *A repository script, not a `corvid` subcommand,* as the proposal records.

**Proof.** `python scripts/test_launch_check.py`, seven tests on made-up repositories: an open wrong-results item fails the gate and items elsewhere do not; a list without the heading fails; a page with examples outside the test fails and is named with its count; fragments and design history are not counted; a gate that did not run is not a pass; the report counts what does not pass. The whole check was run on this repository, with the cargo gates.

**Not tested, and not wired in.** The unit tests are not run by CI yet, and neither is the check: wiring it into the release workflow waits on the owner's decision whether a failing gate stops a release (slice 5).
