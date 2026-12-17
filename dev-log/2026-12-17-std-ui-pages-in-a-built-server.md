# A built server answers a `std:ui` page

2026-12-17. Issue #690.

## What was done

With `join` on a list of strings (#692), function values of any native type (#707, #776, #781) and records from an imported file kept whole inside a list (#778) on main, a program that imports `std:ui` builds as native code. Nothing in the code generator changed in this slice; it adds the proof the roadmap item asked for and closes it.

- `crates/corvid-cli/tests/native_routes.rs::a_built_server_answers_a_std_ui_page_as_corvid_serve_does` serves `ui.page` and two `ui.styled_page` pages from `corvid serve` and from a built server and holds status, type and body equal.
- By hand: `ui.paragraph([ui.h1("Hi"), ui.text("there")]).html` built as a binary answers what the interpreter answers, and frees all 25 of its allocations.

## Found

- A form is still refused in a native program. It had no open item on the backend list, so one was added under the `std:ui` item.
- `ui.text` renders a `<p>`, so `ui.paragraph([ui.text(...), ...])` writes a `<p>` inside a `<p>`, which a browser closes early. Both servers write the same thing; it is `std:ui`'s, so it was told to the session that owns `std/ui` rather than changed here.

## Tested

- `native_routes` (the new test): 1 passed. The whole file, 20 tests, was run once before the push.
- Not tested: forms (refused), and a page with every `std:ui` element.
