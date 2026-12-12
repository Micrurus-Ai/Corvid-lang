# The launch check

Market readiness, item 42. Status: decided, being built; slices 1, 2 and 5 are done.

## The problem

Before a release is announced, someone has to answer "is everything we say true, and does everything we show work?" Today the answer is spread over a list in a markdown file, a dozen CI jobs with names from old phases, and memory. On 2026-12-10 alone, checking by hand found a book section teaching a keyword that does not exist, a recipes page where nothing compiled, and the book's longest chapter outside the test that compiles its examples. Each was found by accident.

## The design

One command, `python scripts/launch_check.py`, run from the repository. It prints each gate with a tick or a cross and why, and exits non-zero if any gate fails.

```text
python scripts/launch_check.py

  ok    no open item under "Wrong results"
  ok    every example in the README, the book, the guides and the recipes compiles (9 pages listed as checked; 0 pages with examples are outside the test)
  ok    every tour topic plays to the end
  FAIL  3 claims in the README have no evidence row (docs/meta/launch-claim-audit.md)
  FAIL  the playground is not built (item 48)
  ...
2 of 7 gates fail
```

The gates:

| Gate | How it is checked | State today |
|---|---|---|
| No open item under "Wrong results" | Reads `docs/launch/market-readiness.md` | Passes |
| Every page with examples is in the test that compiles them | Lists every `.md` under `docs/` and the README with a `corvid` block, and fails for any not in the test's list | Passes once the browser chapter's pull request merges |
| Every example compiles | Runs that test | Passes |
| Every tour topic plays | Runs the existing tour test | Passes |
| The README's first example runs with one command and no credentials | Runs it from a clean directory with recorded answers | Not built |
| Every claim on the front page has evidence | Each sentence under "Why developers choose Corvid" and each row of the comparison table has a row in the claim inventory naming a test | Fails: the inventory was written for the old front page |
| The playground is built, and answers when it is used in a browser | Builds it from the checkout, checks every example through the bindings a browser loads, then opens the page in a headless browser, types in it and presses its buttons | Held from the release after 0.2.2 (waived for 0.2.2 while it was not built) |

A gate that cannot pass yet fails, by name. The check never skips one quietly.

## Decisions

- **A command, not only a CI job.** The person deciding to launch runs it and reads it. CI runs the same command.
- **A script in the repository, not a `corvid` subcommand.** It checks this repository, not a user's program, so it should not ship to every user. The item's `corvid launch-check` was considered for that reason and set aside. The repository's other release checks are Python scripts in `scripts/` too.
- **It reads the list.** The market-readiness list is where "wrong results" are tracked, so the gate reads that section. No second copy.
- **The second gate is the one that would have caught today's findings.** A page with examples that is not compiled is a failure, so a new page cannot be added outside the test.
- **It does not block merges.** It is run on release branches and by the release workflow.

## Decided by the owner

**A failing gate stops a release** (2026-12-10). The release workflow runs the check, and a stable or beta tag is published only when every gate passes. To release before a gate can pass, the gate is removed in `scripts/launch_check.py` with the reason beside it, in a change a reviewer sees.

Nightlies are built from `main` every day as prereleases and are not held to the check; holding them would stop nightlies until the last gate is built.

## Slices

1. *Built in the browser chapter's pull request:* every book chapter with examples is in the test; the recipes page too.
2. The command with the first four gates, and a test that the "pages outside the test" gate fails when a page is left out.
3. The README's first example run from a clean directory.
4. The claim inventory rewritten for the current front page, and its gate.
5. Wiring into the release workflow: a `launch-check` job that `publish` needs.

## Not in this proposal

Benchmarks, the outsider test and the security review. They are checks a person makes, recorded on the list, not things a command can verify.
