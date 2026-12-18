# A date field's calendar button shows focus

**Date:** 2026-12-18. Issue #982.

## What was wrong

The accessibility walk (`scripts/accessibility_walk.py`, #972) reported no visible focus on the booking example's date field and on its calendar component. Checked in Chromium by Tabbing through the page in light and dark, with a screenshot at each stop:

- **The date field.** Its day, month and year show the look's 2px outline. Its calendar button, the next Tab stop, does not. The field is still the focused element but no longer matches `:focus`, so the look's `input:focus` rule stops applying. Only the browser's thin box around the icon is left. **Fixed here.**
- **The calendar component** (`calendar-date` from cally, a third-party web component the example loads). Its focused day is drawn solid with a white outline, and its Previous and Next buttons get the browser's focus ring. The walk read the outer element's style, not that of the focused button inside its shadow DOM, so this was a false positive. **No change.**

## What was built

`page-look.css` gives `input:focus-within` the same outline as `input:focus`. The field matches `:focus-within` while its calendar button has focus, which was checked in the browser before the change.

`scripts/verify_page_look.py` gains a date field in its sample page. It Tabs to the field's calendar button and requires the outline at 3:1 or more, as for the other controls.

## Tested

On Ubuntu 24.04 (WSL2), Chromium through Playwright:

- `verify_page_look.py` failed before the change ("a date field shows focus on its calendar button at 0.00:1", in light and dark) and passes after.
- The booking example served with the rebuilt `corvid`: the calendar button's stop now shows the 2px outline, in light and dark.
- `verify_page_look.py` in Edge on Windows, through the browser workflow (`suite=page_look`): passed.
- `pages_look_good_by_default` (2), `keep_the_look_change_a_colour` (1) and the runtime's look tests (3): passed.

Not tested:

- Firefox and Safari, which draw a date field their own way. The rule only adds an outline, so it cannot remove one there, but whether their calendar buttons needed it was not checked.
