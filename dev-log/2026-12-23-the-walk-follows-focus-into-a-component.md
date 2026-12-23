# The accessibility walk follows focus into a component

Readiness item 311, issue #1215.

## What was wrong

`scripts/accessibility_walk.py` tabs through each page and reads `document.activeElement` to see whether focus is drawn. A web component that keeps its controls in an open shadow root (the booking example's `calendar-date` and `calendar-month`, from cally) is what `document.activeElement` names when a day or button inside it has focus. The walk judged the outer element, which draws nothing, and reported "focus not shown" on both on every run, though #982 had checked in a browser that the controls inside draw focus. It also reported them with no text, so a reader could not tell which control was meant.

## What changed

- The walk's focus reader (`FOCUSED_CONTROL`, now a named constant) follows focus through each open shadow root (`shadowRoot.activeElement`) to the element that holds it. Focus counts as drawn when that element shows an outline or a box shadow, or when the component around it does (its own `:focus-within` style). For an element with no shadow root the two are one element, judged by the same rule as before. A closed shadow root cannot be looked into, so its host is judged alone, as before.
- A finding names the component's tag and the text of the control inside it.
- axe is imported inside `main`, where the walk uses it, so the new test needs only Playwright.
- `scripts/test_accessibility_walk.py` holds it on a page with no server: two components whose inner button is ringed or whose own `:focus-within` rings them pass; a component drawing nothing and a plain button drawing nothing are reported; a plain button with a ring passes. CI runs it in the job that already installs Playwright and Chromium, after the measure step.

## Decisions

- **Accept the host's own style too.** A component may draw focus around itself while a control inside has focus. Judging only the innermost element would report such a component, so either drawing counts. Neither is accepted for an element that draws nothing, so the check is not weaker for ordinary controls.
- **No CI step runs the walk itself.** It serves every example and takes minutes; it stays a script run by hand. The focus reader's test is the part CI now runs.

## The three tiers

This is a tool that checks the interface tier's pages; it changes nothing a program does. Its gain is that the walk's report is empty when nothing is wrong, so a real loss of focus is not lost among findings a reader has learned to skip.

## Tested

- **Seen failing first.** The new test run against the walk as it was on main: 3 failures and 1 error of 6 (the old reader reported both `inner-card`s, with no text, and has no `FOCUSED_CONTROL`). Against the changed walk: 6 of 6 pass. Run in WSL with Playwright's Chromium.
- **The walk over every example** (`scripts/accessibility_walk.py --every-example`, corvid built from this branch), with the walk as it was and as it is, on the same build: 46 pages walked in each, light and dark. Before: "focus not shown on `<calendar-date>` ''" and "`<calendar-month>` ''" in booking, exit 1. After: no findings, exit 0. In both, `palette` did not start (16 errors from its package import, which `scripts/verify_picker_package.py` sets up), as in earlier runs.

## Not tested

- The CI step itself: it runs on this pull request.
- A component with a closed shadow root, or one nested inside another component's shadow root: the loop follows nested open roots, but no example or test page has either.
