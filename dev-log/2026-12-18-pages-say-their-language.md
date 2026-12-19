# The pages Corvid writes itself say their language

**Date:** 2026-12-18. Issue #971.

## What was wrong

A walk of every example's pages with axe-core found `html-has-lang` on 14 to 17 apps. Two causes:

1. The pages the runtime writes itself start with `<html>` and no `lang`: the sign-in page and step pages (`browser_answers.rs`), the refused-form page (same file), the approver's pages (`serve_cmd/approvals_page.rs`), and the evaluation report (`eval_runner/render.rs`).
2. `ui.page` in `std/ui.cor` calls `document_page("", …)`, so a program's own pages carry no language either.

This change fixes the first. The second is the program's language, not Corvid's, so it needs a declaration in source and gets a proposal of its own. Guessing English for a program's page would be a hidden default.

`moved_on.rs` was left alone: its test helper imitates `ui.redirect_page`, which already sets `lang`.

## What was built

- `lang="en"` on each page above.
- `scripts/accessibility_walk.py`. It serves every example that has a server or action and draws a page, signs in with every role when dev sign-in is on, and visits `/`, the GET routes `corvid serve` lists at start-up, and the links on those pages. Each page is checked with axe-core in light and dark and walked with Tab. Its opening comment lists what it does not cover.

## What the walk found, beyond this change

- Contrast: no violations, light or dark.
- `page-has-heading-one` on 9 apps: `ui.page` puts its title only in `<title>`. A separate change draws it as an `<h1>` when the content has none.
- Booking: no visible focus on `input[type=date]` or on the calendar component's day and month buttons. The calendar is a third-party component with its focus inside shadow DOM, so that result needs a check in a browser before anything is changed. A separate change.
- `examples/palette` does not start until `scripts/verify_picker_package.py` has installed its package. Filed as #922.

## Tested

On Ubuntu 24.04 (WSL2), with `main` merged in and no conflict:

- `browser_answers` (16 tests), including the new `every_page_the_server_writes_itself_says_its_language`.
- The approvals page tests (6), with `lang` assertions added to `the_decision_page_says_what_the_endpoint_said`.
- `eval_runner` (4), which now reads the written report and checks its `lang`.
- `accessibility_walk.py --every-example` ran end to end over 46 pages.

Not tested:

- The new assertions were not run against the code without the fix. They check for the string `<html lang="en">`, which the old pages did not contain, so they would fail, but that was argued, not run.
- The walk does not run in CI. It needs Chromium and serves every example, so it is a tool to run by hand for now.
