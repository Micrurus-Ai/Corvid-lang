# A page names itself in a heading

**Date:** 2026-12-18.

## What was wrong

The accessibility walk (`scripts/accessibility_walk.py`, #972) found `page-has-heading-one` on 9 example apps. `ui.page` put the page's title only in `<title>`, which a screen reader announces but does not offer as a heading to jump to. A page whose author wrote no `ui.h1` had no top-level heading at all.

## What was built

`std/ui.cor` gains `titled_main(title, around, content)`. It draws the title as `ui.h1(title)` at the top of `<main>` unless the content, or the views around it, already hold an `<h1`. `ui.page`, `ui.page_in_language`, `ui.navigation_page`, `ui.styled_page` and `ui.localized_page` use it. `ui.page_with_landmarks` passes its header as `around`, so an `<h1>` in the header counts.

Detection reads the views' HTML for `<h1`. Escaped text (`ui.text("<h1>")`) becomes `&lt;h1&gt;` and does not count. Trusted markup with an `<h1 ...>` does.

`ui.redirect_page` is left as it was: the page moves on at once, and a test elsewhere copies its exact bytes.

## Alternatives considered

- **A compile error when a page has no `ui.h1`.** That is stricter, but it makes every short page longer to write, and the title already says what the heading should be. Rejected under "the common case is the shortest".
- **A heading hidden visually, for screen readers only.** It would change nothing a sighted person sees, but it splits what the two kinds of reader are told. Rejected: one heading, seen by everyone.
- **A new `ui.titled_page`.** A second spelling of the same thing. Rejected under "one obvious way".

## Stability

A page with no `<h1>` of its own now shows its title as a heading. That is a visible change to what a correct program draws, so it needs its own line in the release notes. The learnings entry says how to keep a different heading.

## Three tiers

The interface gets the heading. The backend draws the same page on `corvid serve` and in a built server, from the same `std/ui.cor`. An assistant reading the page as typed state is unaffected.

## Tested

On Ubuntu 24.04 (WSL2):

- `browser_views`: four new Corvid tests. A page with no heading is named by its title. A page with its own `ui.h1` gets no second one. Escaped text that mentions `<h1>` does not count. An `<h1>` in the header counts. Two existing assertions were updated for the new heading. With the `std/ui.cor` change set aside, the new tests and the two updated ones fail. With it, they pass.
- `native_routes::a_built_server_answers_a_std_ui_page_as_corvid_serve_does` now requires `<main><h1>Own</h1>` and `<main><h1>None</h1>`, and exactly one `<h1` on each page. It compares `corvid serve` with the built server byte for byte, so the same rule holds in native code.
- Passed: `pages_look_good_by_default` (2), `keep_the_look_change_a_colour` (1), `an_approved_page_is_shown_as_a_page` (1), `a_form_to_a_signed_in_route_carries_its_token` (1), the spec site's test (1).
- `verify --corpus tests/corpus` exits 1 on the deliberate `should_fail/tier_disagree.cor` only.

Not tested here:

- `serve_smoke` (2 of 34) and `examples_gallery` (1 of 6) failed on this machine because they call Python. The Python plugin `libcorvid_python.so` is not built in this machine's target directory, and numpy is not installed. Neither test draws a page. CI runs them.
- The 9 example apps were not walked again with `scripts/accessibility_walk.py` after the change.
