# Adding an error code no longer makes another pull request's page stale

## What was wrong

`docs/reference/errors.md` is generated, and `the_error_reference_matches_the_diagnostic_kinds` fails when the committed page differs from what the compiler's diagnostic kinds generate. The page carried one line that summed over every code: "**242 of 276** error and warning codes can show a fix on a `help:` line."

Every pull request that adds a code rewrites that line. Two such pull requests open at once each regenerate it against the same `main`, so each writes the same new line ("243 of 277"). Git sees the same change on both sides and merges it with no conflict, the page is one code short, and `main` fails its test. Main has no required checks, so nothing stops this before the merge. It happened three times on 2026-12-25 and 2026-12-26 (#1370 with #1381; #1394), fixed by hand on `main` as c4d52ce48 and 63ebe65f9.

## Who reads the number

Only the page itself. No front-page claim (`docs/launch/front-page-claims.md`), launch check gate, README or site page quotes it. It answers readiness item 90: "count the error codes that carry a suggested fix, publish the number, and raise it." The `Help` column, `Yes` or `No` on each code's own row, says the same thing code by code.

## Decision

The committed page carries no number that changes when a code is added (option (a) of the brief). In its place, one sentence with no number: "`Yes` in the Help column means the code can show a fix on a `help:` line, for some or all of what you might write." Every row is still held by the drift test.

The number is published where it is computed when it is read: a launch check gate, `the error codes that can show a fix are counted`, counts the page's own rows when the check runs and prints "242 of 276 error and warning codes can show a fix on a `help:` line, read from docs/reference/errors.md". The release workflow runs the full launch check, so each release's log states the number true for that release. The gate fails, naming the code, if a row says neither `Yes` nor `No`, and fails if the page or its tables are missing, so it never reports a count of nothing.

`error_reference_counts_codes_with_help` keeps its floor (at least 212 codes with a fix, so the number can only go up) and now also checks that the rows saying `Yes` are exactly the codes with a fix.

## Alternatives

- **(b) Keep the count and leave it out of the comparison.** The page would then show a number that is wrong after any two such merges, until someone regenerates it. "Nothing is claimed before it is built" says a public number is true when shown, so a line the test does not hold cannot stay on a public page.
- **A count per area.** Two pull requests adding codes in different areas would rewrite different lines, but two in the same area would write the same new line and hit the same silent merge. It narrows the problem without removing it.
- **Check the count line against the committed page's own rows instead of the generator.** After the merge, both sides' rows are present and the count line says one fewer, so this fails on `main` exactly as before. Any number committed to the page that depends on the set of codes has this problem; only leaving it out removes it.
- **A `corvid explain --stats` command.** There is no `corvid explain` command (explaining a code is the compiler's tool for coding assistants, `compiler_mcp.rs`), and a new command for one number is more surface than the problem needs. The launch check already runs at every release and already reads the pages a release publishes.

## Rows added next to each other

Rows are ordered by code inside each area, so a new row goes where its code belongs, not at the end of the page. Two pull requests adding codes in different areas, or far apart in one area, insert at different places and git merges them into the page that generating with both gives. Two pull requests that each take the next free code in the same area insert at the same place, and git reports a conflict. That is loud: GitHub will not merge a pull request with a conflict, and its author merges `main` in and regenerates. Such a pair also collides in the diagnostic kind's `code()` match, so no layout of the page could avoid it.

## Made stronger on the way

The launch check's table reader split a row at every `|`, including an escaped `\|` inside a cell. One row of the error reference has one, so a gate reading that page would have dropped the row. `table_rows` now splits only at unescaped pipes; the error-codes test holds it with a meaning that contains `\|`.

## Tested

- `two_added_codes_merge_into_the_page_both_would_generate`, a unit test of the page generator: it renders the page for a set of codes without E0002 and E0208 (both with a fix, in different areas), then with each, then with both. It holds that adding a code changes no existing line, and that the lines of the base and the two one-code pages, kept in order, are the page generated with both. Before the change it failed: "adding E0002 rewrote lines another pull request may also rewrite: [\"**240 of 274** error and warning codes can show a fix ...\"]". After: passes.
- `cargo test -p corvid-driver --lib error_reference`: 7 passed, after regenerating `docs/reference/errors.md` with `CORVID_UPDATE_SNAPSHOTS=1`, and again without it.
- `python3 scripts/test_launch_check.py`: 44 passed, including four new tests of the gate (the count read from rows with retired codes left out and an escaped pipe in a meaning; a row that says neither; a missing page or table; the committed page counted and carrying no total).
- `python3 scripts/launch_check.py --skip-tests`: the new gate reports 242 of 276, the same as the line it replaces.

## Not tested

- An actual pair of pull requests merged one after the other on GitHub; the unit test stands in for git's line merge by checking the property git's merge relies on (pure insertions at distinct places).
- The full launch check with its test gates; only `--skip-tests` was run, and it fails on gates unrelated to this change that need the tests run.
