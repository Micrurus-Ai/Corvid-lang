### `corvid migrate` says one line unless asked

**Why.** `corvid migrate up` printed its one useful sentence and then thirteen lines of fields that repeat it. The second AI tester (2026-12-13) listed it among the messages that do not help (market readiness item 129, the second of three).

**What this change does.**
- `corvid migrate status` and `up` print the sentence. When the files and the history disagree, each disagreement follows on a `drift:` line and the command exits `1`, as before.
- `--details` prints the fields after the sentence, unchanged, for a script or a closer look.
- The proposal is `docs/proposals/migrate-says-one-line-unless-asked.md`.
- The two repository scripts and two example runbooks that read or show the fields now pass `--details`. The CLI reference says which is which.

**Decisions.** In the proposal: the common case is the shortest, so the fields are opt-in instead of a `--quiet` to hide them; `--details` over `--verbose`, which no other command has and which does not say what is added; a `--json` report is the better form for scripts and is filed as later work.

**For someone upgrading.** A script that reads `applied_count:` or `status:applied` from `status` or `up` must pass `--details`. This belongs in the next release's notes under "what changed meaning".

**Not done here.** `corvid migrate down` still prints only fields and no sentence (item 61a). It keeps its fields until it has a sentence.

**Found while doing this.** A shell heredoc halved the backslashes in a test I was writing, which split string literals over two lines. The file still compiled, since a Rust string may hold a line end, and would have compared wrongly on a checkout with different line endings. Repaired before the first run.

**Tested.** `without_details_status_and_up_say_one_line` holds the exact output of `status`, `up` and a second `up`, and that drift prints the sentence and only `drift:` lines with exit `1`. The existing migrate suites pass with `--details`, as do the closed-pipe and missing-table suites.

**Not tested.** Postgres: its tests need a database and run in CI; the change there is passing the flag through. The two Python scripts were not run.
