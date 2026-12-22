# A nightly that publishes nothing opens an issue

Readiness item 84.

**What was wrong.** The `report` job of `release.yml` has opened an issue for a failed scheduled build since #323 (2026-12-07). It worked twice: #372 and #582. On 2026-12-16 and 2026-12-17 the nightly failed again: the `aarch64-apple-darwin` leg was "not acquired by Runner of type hosted even after multiple attempts" and was cancelled, so nothing was published. The run's own conclusion was `failure`, and the `report` job ran and succeeded. But it decided whether the build failed from `contains(needs.*.result, 'failure') || contains(needs.*.result, 'cancelled')`, and its log shows `FAILED: false`. The results GitHub handed it held neither word, so no issue was opened, and two days of failed nightlies were again noticed only by someone looking.

**What.** The job no longer trusts a failed leg to show up in `needs.*.result`. It decides in its script, from three inputs:

- the jobs' results, joined;
- whether `main` moved since the last nightly (`prepare`'s `fresh`);
- whether `publish` succeeded.

A build failed when any job failed or was cancelled, or when `main` moved and nothing was published. A day `main` did not move still says nothing. The issue's body now also says that a leg cancelled or never given a runner has no log, and gives the command that runs it again.

Moving the decision into the script is what makes it testable. `scripts/test_failing_nightly_issue.py` runs the job's own script from `release.yml`, with a stand-in `gh` that records what it was asked. It covers seven cases: a failed build, the 2026-12-17 shape (no failure in the results, nothing published), a comment on an open issue, closing it once a build publishes, a day `main` did not move (with and without an open issue), and a `prepare` that failed. CI runs it next to the site-docs test.

**Tested.** `python3 scripts/test_failing_nightly_issue.py`: 7 passed. Against the old workflow the script errors on its own `set -u`, because it read a `FAILED` the expression computed; the old behaviour on the 2026-12-17 shape is the run's log, `FAILED: false` and no issue.

**Not tested.** Why GitHub's `needs.build.result` held no `cancelled` for a matrix leg that was cancelled is not found out here; the rule no longer depends on it. The workflow itself runs only on the schedule, so the change is first seen on the next nightly after it merges.
