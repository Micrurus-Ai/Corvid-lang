# A server's pages say their language

Readiness item 240, issue #1167, slices 1 and 2 of `docs/proposals/a-servers-pages-say-their-language.md` (merged as #1113; the one working day for an objection to the grammar passed with none), with slice 3's examples and documentation.

## What was built

- **Grammar.** `page language: "<tag>"` is a line of a `server` block, beside `runs kept:`, at most once per server. `page` and `language` are contextual, so both stay ordinary names elsewhere. `ServerDecl.page_language` holds the tag and its span. The formatter needs no rule of its own: it spaces the line as any `name: value` line (held by a round-trip test). `docs/reference/grammar.md` has the production, held by `grammar_drift`.
- **Check.** The tag is read by `corvid_currency::Locale::parse`, the function a `Locale` literal is checked with, so the language refuses a tag in one place that it refuses in the other. A tag it refuses is E0743, naming the server and the tag, with the reason (`it is not a well-formed BCP 47 tag such as en-US`, or `CLDR has no data for its language`). The check is in its own file, `corvid-types/src/checker/page_language.rs`.
- **The warning.** A server with a route that answers `html` and no `page language` is W0702, once per server, on its name, with the words in the proposal. It is a warning, as the stability page requires, and not in `STOPS_COMPILING`: `corvid upgrade apply` cannot add the line, because it cannot know the language.
- **Both servers.** The IR's server carries `page_language`. `corvid serve` gives it to each route's `RouteMeta`; a built server's route table carries it for each route, and the runner reads it. Both pass it to `corvid_runtime::page_look::with_the_look_it_declares`, which calls `corvid_runtime::page_language::with_language`, so both write it with one function.

## Decisions as built

- **`with_the_look_it_declares`, not `with_look`.** The proposal named `with_look`. As the code stands, `with_look` finishes the pages Corvid writes itself (sign-in, a refused form, the approver's pages), which say `lang="en"` and keep it until slice 4. A page a program returns is finished by `with_the_look_it_declares` on both servers, so that is where the language goes. It is written whatever the page's styling: a page with its own CSS still needs a language.
- **Reading `<html>` as a browser does.** `with_language` finds the `<html>` start tag in any case (not `<html-card>` or `<htmlx>`), reads its attributes one by one up to the `>` outside a quoted value, and writes `lang` only when none of them is `lang`. So `class="a lang b"` or `data-lang` is not a language, and `<html data-note="a > b" lang="de">` keeps `de`. A page with no `<html>` is left as it is (filed as 285).
- **The tag as written.** `Locale::parse` would make `en-us` into `en-US`; the page carries what the source says. Both are the same language to a browser and a screen reader.
- **Defence in depth.** `with_language` writes a tag only if it is letters, digits and hyphens. The checker already refuses anything else, so this never changes a served page; it keeps a value from outside the checker from ever being written into an attribute.
- **Two servers in one program for the test.** The both-servers test puts a server with `page language: "fr"` and one without it in one program, so one native build proves both: the declared language written, and a server with none sending its pages as before.

## The three tiers

- **Interface.** Every page a server sends says its language with no change to the pages, so a screen reader uses the right voice and a browser offers translation from the right language.
- **Backend.** The server knows its pages' language, so a page Corvid writes can later be written in it (slice 4).
- **AI.** An assistant using the server's declared actions gets typed data, not pages, so nothing changes for it; an assistant reading the page is told its language by the page.

## Tested

- **Seen failing first.** With the checker's call (`check_page_language`) and the runtime's call (`with_language` in `with_the_look_it_declares`) stubbed out, 3 of the 5 new checker tests failed (the error and both warning tests; the two that hold that nothing is said passed, as they should), and both new CLI tests failed: `check` printed no W0702, and both servers sent `<html>` where the test wanted `<html lang="fr">`. Restored, all pass.
- `cargo check --workspace --tests`: clean.
- Library tests of corvid-syntax, corvid-types, corvid-runtime, corvid-codegen-cl, corvid-ir and corvid-ast with nextest: 2012 run, 2012 passed (2 skipped). This includes the 5 new checker tests and the 5 new `page_language` runtime tests.
- corvid-syntax integration tests: `a_server_says_its_page_language` (6, new) and `grammar_drift` (4): 10 passed.
- corvid-driver: `error_reference` (6), after regenerating `docs/reference/errors.md` with `CORVID_UPDATE_SNAPSHOTS=1` (E0743 and W0702 added).
- corvid-cli: `a_servers_pages_say_their_language_on_both_servers` (2, new: the same program served by `corvid serve` and as a built server, each page's `<html>` tag and whole body compared; and `corvid check`'s warning), `fmt` (6, one new).
- corvid-cli: `pages_look_good_by_default` (2) and `a_built_server_compiles_without_warnings` (1: the project board, which now declares its language, builds as a server with no warning).
- corvid-driver: `book_snippets_compile` (7), with the new book section's program among the compiled blocks.
- `corvid check` on every example that now declares `page language: "en"`: 24 of 25 report no errors and no W0702. `examples/palette` reports 16 errors, all from its package import, which needs `scripts/verify_picker_package.py` to set up; the new line is not among them.
- The accessibility walk (`scripts/accessibility_walk.py --url`, axe in Chromium, light and dark) on `examples/trail_report` and `examples/reading_plan` served by `corvid serve`: each sends `<html lang="en">`, and the walk found nothing on either page, `html-has-lang` included.

## Not tested

- The rest of the workspace's tests, among them `native_routes`, `browser_views`, `serve_smoke` and `an_html_route_refuses_with_its_status_on_both_servers`; CI runs them (`full-ci`). The machine's disk had about 2 GB free, too little for more test programs and built servers.
- The accessibility walk over every example (`--every-example`); two were walked.
- A program whose `server` sits in an imported module (`examples/reading_list/src/reviews.cor` has one): the line parses and checks there, as `corvid check` above shows, but no test serves such a page.

## Filed

- 285: a route that returns part of a page (`"<h1>Bonjour</h1>"`) is sent with no language, title or look, because it has no `<html>`.
- 287: `corvid build --target web` writes a `server component_page:` into the author's `main.cor`, which `corvid check` then warns about (W0702), and Corvid cannot add the line without guessing the language.
