### The launch check stopped the 0.2.2 commit, and two of its gates now run on pull requests

**What happened.** With everything for 0.2.2 merged, the whole launch check was run on the commit the tag was to point at. It failed:

```text
FAIL  every page with examples is in the test that compiles them
      1 pages with 1 examples are outside ...book_snippets_compile.rs: docs/reference/recorded-answers.md (1)
```

The change that made a question nobody recorded catchable (#503) added an example to the recorded-answers reference. That page had no compiled example before, so it was not on the docs test's list, and the new example was compiled by no test. The pull request's own description called it "a compiled example"; it was one I had checked by hand, not one the test holds. The release workflow would have refused to publish.

**What changed.**
- `docs/reference/recorded-answers.md` is on the docs test's list. Its example compiles.
- `python scripts/launch_check.py --on-a-pull-request` runs the two gates one change can break with no test failing: a page with examples outside the docs test, and a front-page claim with no evidence. CI runs it, and the launch check's own tests, on every pull request.

**Why those two.** The gates that run tests are CI jobs already. The gates about the release's state (an open wrong-results item, the playground) are not a single pull request's to pass.

**Tested.** The docs test passes with the page added. A new test adds a page outside the list and sees the pull-request gates fail on it. The two gates pass on this change.

**Not tested.** The whole launch check again on this change; it is to be run on the commit the tag will point at, as before.

**The lesson, recorded for the scorecard.** "Compiled by a test" is a claim about the test's list, not about the block's tag. Check the list.
