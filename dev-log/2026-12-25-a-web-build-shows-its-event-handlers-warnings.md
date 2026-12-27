# A web build shows its event handlers' warnings

Readiness item 449, found with 441 (#1338). `corvid build --target web` showed the warnings of `src/main.cor`, but none for `src/events.cor`, the file of the page's event handlers. The build compiles that file with the generated component handlers appended after the author's text, so its warnings would have pointed at lines the author never wrote, and #1338 left them out.

## What changed

- The web build reads `src/events.cor` before it appends the generated handlers. It shows the warnings of the compile it ships through the one renderer, `show_warnings`, against that file and the author's text (`build_cmd/web.rs`).
- A warning is kept when it falls inside the author's text. The generated handlers come after it, so a span there reads the same against the author's file, with the same line and column. A warning past the author's text points into generated code and is left out (`authored_warnings`). A warning about a module the file imports carries its own source and is kept.
- The warnings are shown whether the handlers build or stop, before any errors, as every other target shows them.

## Found on the way, and fixed here

Every `component` and every `browser callback` gave `W0211`, "`fn` is now `calc`: write `calc <name>`", at the author's `component` or `browser` keyword. The parser lowers both by writing source text and parsing it, and that text still said `fn`, so the checker took the generated function for one the author spelled the old way. `corvid check` already showed it for any file with a component or a callback; with this change the web build would have shown it for every callback too. The three places that write such text (`parser/authoring.rs` twice, `parser/decl/local_type.rs` once) now write `calc`. The test `a_component_and_a_browser_callback_give_no_fn_warning` holds it.

## Decided here

- **The warnings of the compile that ships, not a second check.** Checking `src/events.cor` on its own would check a different program. `corvid check` parses the file without the browser exports the web build gives it, and without the generated handlers that sit beside it. The build's own compile is the one whose warnings matter. Dropping the generated part needs only the length of the author's text, because the generated part is appended after it.
- **A warning in the generated part is left out, not moved.** The generated handlers come from a component's `on click:` blocks. Their code is the compiler's, written from the author's component, and a warning about it would point at text no one can edit. Whether any warning ever falls there was not measured. In the tests here, the build shows exactly the warnings `corvid check src/events.cor` shows, so none was dropped that the author could act on.
- **The build agrees with `corvid check src/events.cor`.** For the test's file, both show the one `W0214` at `events.cor:3:` and count one warning.

## Tested

- New `a_web_build_shows_its_event_handlers_warnings` (2 tests). A web project with one component and an `events.cor` whose calc has a parameter it never reads builds, shows `W0214` at `events.cor:3:`, counts one warning, and `corvid check src/events.cor` says the same. A warning-free `events.cor` shows no warning at all. Both failed before the change: the first for the missing warning, the second for the `W0211` on the component.
- New `calc_declarations::a_component_and_a_browser_callback_give_no_fn_warning`. It failed before the parser change and passes after.
- Still passing: `calc_declarations` (all), `a_build_shows_the_warnings_check_shows` (3), `browser_views`, `corvid-syntax` (all).

## Not tested

- A warning inside a module `events.cor` imports (kept by `origin`) has no test.
- `cargo check --workspace` and the corpus gate were not run; the change touches two lowering strings and one build function.
