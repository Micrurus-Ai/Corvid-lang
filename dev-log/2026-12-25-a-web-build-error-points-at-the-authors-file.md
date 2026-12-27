# A web build's error points at the author's file

Readiness item 491, found by #1366. A `src/main.cor` with a component and no server builds for the web by appending a server the build writes: `server component_page`, serving the component at `GET /`. Without a `traces:` line, `corvid build --target web` failed with `E0723` ("does not say whether their requests are recorded") at lines 12-14 of `src/main.cor`: the generated server's lines, which the author's file does not have. The author was told to fix code they could not see.

## Decided here

**The recording choice stays required; the error moves to the author's file and gives the line to add.**

- The generated server is a real server. Once deployed it answers every person who opens the page, and `traces:` decides whether those requests are kept on disk. That is a privacy and cost choice with more than one reasonable answer (record nothing, or record each visit for a set time), so under "no hidden defaults" the source declares it. A page whose server the author did not write is still served to people; the author not having written the server does not make the choice any less theirs. Adding `traces: none` silently to the generated server would be the default the rule forbids.
- The error now points at the author's `component` keyword, the declaration that makes the build serve a page, and says: "`src/main.cor` has no server, so the build serves component `X` as a page, and the file does not say whether the requests people send that page are recorded". The help line gives the fix: add `traces: none` as the first line of `src/main.cor`, or a `traces:` block with `location:` and `keep:`. It keeps its code, `E0723`.
- Considered and not chosen: pointing at line 1 of the file. The component is what causes the page to be served, so it is the place a reader connects to the message; line 1 may be a comment.

**No error from a web build points into generated text, and none is dropped.** #1366 left out warnings past the author's text in `src/events.cor`. Errors are never left out: each is moved.

- `src/main.cor`: every error from compiling the page with the generated server that falls past the author's text moves to the author's `component` keyword. Besides the `traces:` one, which has its own message, each keeps its message and code and gains a help line saying it is in the page server the build writes for that component. Errors are now rendered against the author's text, not the text with the server appended.
- `src/events.cor`: an error past the author's text is in a handler generated from a component's event. It moves to that event in the author's file (`main.cor:LINE:COL`), read through the same line mapping the running handlers use for their locations. That mapping was inline in the driver; it is now `corvid_driver::component_location`, one reading for both. A line it cannot place goes to the first event, never dropped.
- Both live in `crates/corvid-cli/src/build_cmd/web/generated_text.rs`, one responsibility: showing errors from generated text at the author's source.
- `Component` (the parser's record of a component for the browser) now carries the span of its `component` keyword, so the build can point at it.

## Three tiers

The interface tier is the one this serves: a page author with no backend code gets a message about their own component. The backend tier's rule (a served program declares whether it records requests) is unchanged and now reaches a page-only program by name. Nothing here is exposed to an assistant.

## Tested

- New `a_web_build_error_points_at_the_authors_file` (2 tests). A component-only `src/main.cor` without `traces:` fails with `E0723`, names `component \`ReadingCounter\``, gives `traces: none`, and every `main.cor:` location it names is line 3, the component. The same file with `traces: none` builds and writes `target/web.tar`. The first failed before the change (the error pointed at line 12); the second passed before and after.
- New unit tests in `build_cmd/web/generated_text.rs` (4): an error in the author's text is left alone; a missing `traces:` in the generated server names the line to add; any other error there is moved, not dropped; an error in a generated handler moves to the author's event at the right line and column.
- Still passing: `a_web_build_shows_its_event_handlers_warnings` (2), `browser_views` (5).
- By hand: the test's page built with the new binary shows the error at `src/main.cor:3:1`, under `component ReadingCounter:`, with the help line, and exits 2.

## Not tested

- An error in a generated event handler from a real build: component events only allow `state += N`, and no input was found that makes the generated handler fail to compile. The move is held by the unit test only.
- `cargo check --workspace` and the corpus gate were not run; left to CI.
