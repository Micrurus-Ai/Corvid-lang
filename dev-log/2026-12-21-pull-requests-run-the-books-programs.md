# Pull requests run the book's programs

**What was wrong.** The release's launch check runs every program in the book and the README offline (`gate_book_runs`). A pull request's launch check (`--on-a-pull-request`) reads files only, and its comment said the gates that run tests were CI jobs already; this one was not. So #1103 merged a book example with no page to request, every check green, and the v0.2.7-beta.1 release stopped on it. I also wrote, on #1118, that `--on-a-pull-request` had checked the book's programs: it had not, and the fix was proved only by the beta.2 release run.

**What.** `launch_check.py --book-programs-with <corvid>` runs that one gate with the `corvid` given. The CI job that already builds `target/debug/corvid` for the review-desk check runs it next. The comment on `run_on_a_pull_request` says where the book's programs run.

**Tested.** `scripts/test_launch_check.py`, 42 tests, two new: the option runs only the book gate with the given `corvid` and returns its result; and `ci.yml` runs it after building `corvid`. `scripts/test_book_runs.py` passes. The step itself, on Linux (WSL) with a `corvid` built from main: 33 programs, about nine seconds, every one runs; with the book example as it was before #1118, it fails with `docs/book/19-browser-views.md:672: supply an offline request for this server`, the release's message.

**Not tested.** The CI step on GitHub's runner; this pull request's own run is that test.
